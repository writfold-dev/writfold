//! The engine: session state, and the one function that changes it.
//!
//! [`Engine::step`] is the only `&mut` entry point. It applies one
//! [`Event`] and returns the [`Command`]s that follow. It reads no clock:
//! time is the last `Tick` it was given. Each agent's turn is advanced by
//! [`crate::turn::step`], the calls of one model step by
//! [`writfold_core::native::batch::step`] over it, and a child's requests
//! by [`writfold_core::native::budget`], and by nothing else: a call is
//! dispatched only where the kernel says `Dispatch`, a result is released
//! only in call order, and a request is sent only with fuel left.
use crate::{
    bus::{Envelope, Mailboxes},
    event::{Command, Event, Released, Spent, View},
    id::{AgentId, CallId, Consult, RequestId},
    site::Site,
    tool::{Call, Outcome},
    turn::{Input, Output, Phase, Turn},
};
use std::collections::BTreeMap;
use writfold_core::native::{authority::Act, batch::Batch, budget::Budget};

mod adopt;
mod agents;
mod allowance;
mod approvals;
mod ask;
mod attach;
mod authority;
mod calls;
mod carried;
mod children;
mod clock;
mod compact;
pub(crate) mod compose;
pub(crate) mod cut;
pub(crate) mod effect;
mod goal;
mod instructions;
mod judge;
pub(crate) mod lifecycle;
mod limits;
mod mail;
mod moded;
pub(crate) mod owed;
mod place;
mod questions;
mod refusals;
mod release;
pub mod report;
mod resumed;
mod rewind;
mod says;
mod steer;
mod tasks;
mod tree;
pub use lifecycle::{has_handed_over_turn, is_resting};
pub use tasks::{TaskEntry, goal_reason_words};
pub use tree::Tree;

/// If `id` names a kept folder active in `engine`, returns `(path, write)`.
pub fn kept_by_id(engine: &Engine, id: u64) -> Option<(String, bool)> {
    approvals::work::kept_by_id(engine, id)
}
mod running;
mod said;
#[cfg(test)]
mod tape;
pub(crate) use limits::Limits;
mod session;
mod slots;
pub mod spawn_args;
mod spent;
pub use agents::Permit;
pub(crate) use authority::AtStart;
pub use compact::COMPACT_GAP;
pub use mail::addresses::{address_of, is_finished, local_call_of, parent_of, requests_used};
pub use resumed::RESUMED_SOURCE;
pub use session::reason as ended_word;
mod turns;
mod unlisted;
mod web;

/// How often one turn may continue past a blocked stop; the next blocked
/// stop ends it `Unsettled` (`stop_bounded`, #464). The harness's only
/// bound: a stop rule's own `limit` is for Claude Code's hook and is not
/// read here, since each stop asks Core's rules afresh (#467).
pub const STOP_LIMIT: u8 = 2;

/// The trailer of a call that was running when its turn was interrupted.
/// The trailer of a call stopped while it ran that could not have changed
/// anything (#972, `native::stopped::uncertain`): only its output is lost.
pub const STOPPED_READ: &str = "# stopped: the turn was interrupted while this call ran; it could not write, so only its output is unknown and nothing was recorded";
pub const UNCERTAIN: &str = "# uncertain: the turn was interrupted while this call ran; whether it took effect is not known and nothing was recorded";

/// What a main agent's prompt may spend on model requests, children's
/// shares included. A child's share is [`budget::DEFAULT_FUEL`]; the
/// owner fixed 20, depth 2 and 8 children (#525, 18 December 2026), the
/// root's own allowance is the harness's.
pub const ROOT_FUEL: u64 = 300;

/// A request held back while `mail-deliver` looks at the mail it carries.
#[derive(Debug)]
pub(crate) struct Hold {
    /// What the request carries besides the mail.
    pub released: Vec<Released>,
    pub slots: Vec<Slot>,
}

/// One waiting message and the site's answer about it: `Ok` to deliver,
/// `Err` with why not.
#[derive(Debug)]
pub(crate) struct Slot {
    pub consult: Consult,
    pub envelope: Envelope,
    pub answer: Option<Result<(), String>>,
    /// What `prompt-submit` said about the operator's own words: the rows
    /// it put beside them, or its refusal (#872).
    pub notes: Vec<crate::site::Injection>,
    pub refused: Option<crate::site::Verdict>,
}

/// One agent's state.
#[derive(Debug)]
pub(crate) struct Agent {
    /// The path the host assigned (`addresses`): mail goes by it.
    pub address: String,
    pub former: String,
    /// What it may ask the operator for (#552, #1353), by act.
    pub askable: Vec<Act>,
    /// A child whose agent lifetime has closed for good.
    pub finished: bool,
    /// Agent vs. turn lifecycle, resting, continue, wait, stop, and hand-over (#1839, #1840).
    pub(crate) life: lifecycle::AgentLife,
    /// Its report, when its parent was stopped before a site judged it.
    pub(crate) unchecked: Option<Box<cut::Unchecked>>,
    /// The next request, waiting for `mail-deliver`.
    pub hold: Option<Hold>,
    /// The parent agent and the spawn call this agent answers.
    pub parent: Option<(AgentId, CallId)>,
    pub turn: Turn,
    /// The calls of the model step in progress, by position.
    pub batch: Batch,
    pub calls: Vec<Held>,
    /// Model requests left, children and depth ([`budget`]).
    pub budget: Budget,
    /// What it held when its last response arrived, and how many spawns
    /// that response asked for together: what each of them may be granted.
    pub(crate) sharing: (u64, u64),
    /// The acts this agent does not hold (#1353): its statements are its
    /// parent's plus `authority::attenuate` over these.
    pub lacks: Vec<Act>,
    /// The work tree it writes in: the session's, or one of its own (#526).
    pub tree: Tree,
    /// The turn was ended for want of requests.
    pub spent: bool,
    /// The model was told this turn that few requests are left.
    pub warned: bool,
    /// The `requests` its spawn named, and its writes refused so far.
    pub asked: Option<u64>,
    pub unwritten: u8,
    /// What the next model request will carry.
    pub released: Vec<Released>,
    /// Of a conversation the session resumed with, and whether its next
    /// request is still to say so (#990).
    pub(crate) resume_note: Option<bool>,
    /// The calls a released prompt still owes before its request (#1043).
    pub reads: attach::Reads,
    /// The path of the call the harness made that is in progress.
    pub reading: Option<String>,
    /// The request waiting behind those calls was spent already.
    pub paid: bool,
    /// A mid-turn cut was already tried for the request waiting to leave (#1588).
    pub cut_tried: bool,
    /// The bytes its prompt's files may still bring (#1048).
    pub left: usize,
    /// What the prompt at `prompt-submit` brings.
    pub prompt_brings: Option<Box<crate::event::Attach>>,
    /// When the site being waited on becomes undecided.
    pub deadline: Option<u64>,
    /// The agent's text for the whole turn (the stop site's draft).
    pub last_text: String,
    /// Its text since its last released result: a child's report.
    pub tail: String,
    /// The last words before a released result: what a stopped child had
    /// said, when it said nothing since (#972).
    pub said_before: String,
    /// What the engine counted of its calls, for its report.
    pub tally: report::Tally,
    /// Lines cut from its report, retained.
    pub cut: String,
    /// Its requests, and what the provider reported of them so far.
    pub used: Spent,
    /// What the provider reported for the agent's last response: the size
    /// of its context, which a compaction brings down (#457).
    pub context: Option<u64>,
    /// The prompt submitted and not yet passed by its site, with its paste blocks.
    pub prompt: Option<(String, Vec<crate::event::PasteBlock>)>,
    /// Every prompt submitted to this agent, in order, and whether its
    /// site passed it: what a rewind (#454) counts in.
    pub prompts: Vec<(String, bool)>,
    /// Calls that were running when this agent's turn was interrupted:
    /// intent, no outcome (#529). Reported to the parent when the turn
    /// ends, and counted by the engine.
    pub stopped: Vec<(Call, bool)>,
    /// What this agent's stop site last refused for (#725): the next step
    /// it named, kept until a stop passes. A turn that ends `Unsettled` hands
    /// it to the parent in its report.
    pub owed: Option<String>,
    /// What the stop being judged was refused for, as the policy tells one
    /// obligation from another, and what the last turn ended owing (#916).
    pub brought: Vec<Option<String>>,
    pub carried: Vec<String>,
    /// Owed steps allowed once by the operator and not yet met (#1702).
    pub passed_owed: Vec<owed::PassedOwed>,
}

/// One call of the step in progress, beside what the batch kernel keeps.
#[derive(Debug)]
pub(crate) struct Held {
    pub call: Call,
    /// A returned outcome waiting for its record.
    pub outcome: Option<Outcome>,
    /// Why the call was refused, and what would meet it: released to the
    /// model in call order, as its result.
    pub refusal: Option<(String, Option<String>)>,
    /// When the site being waited on for this call becomes undecided.
    pub deadline: Option<u64>,
    /// A child's own final message, exactly: what `subagent-return` is asked (#527).
    pub child_said: Option<String>,
    /// How the child this spawn call started ended, once it reported.
    pub child_status: Option<crate::tool::Status>,
    /// The site itself said `ask` for this call: something is owed and
    /// was refused twice (#483). Its reason and the one next step. Not a
    /// standing's question: an approval of it meets nothing.
    pub owed: Option<(String, Option<String>)>,
    /// True when the site escalated an unmet obligation (`Origin::Owed`, #1702).
    pub owed_step: bool,
    /// The operator said yes to this very call, in a box.
    pub answered: bool,
    /// `View::CallStarted` was already emitted for this call (#1429).
    pub started_shown: bool,
    /// A rule asked about this call.
    pub ruled: bool,
    /// What a box about this call asks, and what the operator answered yes
    /// to: each effect is its own statement.
    pub asked: Vec<writfold_core::native::authority::Effect>,
    pub answers: Vec<writfold_core::native::authority::Effect>,
    /// What a session approval answers, as judged and again at the start.
    pub session: Vec<writfold_core::native::authority::Effect>,
    pub yes: approvals::Yes, // What its box left standing.
    /// What `authority::again` returned for this call: the answer an earlier
    /// yes to this very run past the sandbox makes of it.
    pub again: Option<writfold_core::native::authority::Said>,
    /// The effects its tool said it has, as journaled with it (#1350).
    pub wants: Option<crate::event::Said>,
    /// The call's arguments did not read (#1836).
    pub unread: bool,
}

/// A session's state.
#[derive(Debug, Default)]
pub struct Engine {
    now_ms: u64,
    applied: u64,
    pub(crate) call_ids: mail::addresses::CallIds,
    next_consult: u64,
    next_agent: u32,
    /// Which agent each call belongs to.
    owners: BTreeMap<CallId, AgentId>,
    /// The instruction files the host said it loaded (#846).
    instructions: Option<crate::instructions::Told>,
    /// The declared profiles, by ID (#531).
    profiles: BTreeMap<String, crate::profile::Profile>,
    /// What the host told of children's models (#975), and what `/model`
    /// chose since.
    children: Option<crate::children::Told>,
    chosen: Option<crate::event::ModelChoice>,
    /// The main agent's model as the view last heard it.
    said_model: Option<crate::event::ModelChoice>,
    /// Why a child's model request failed, until its report says it.
    broke: BTreeMap<AgentId, String>,
    pub(crate) agents: BTreeMap<AgentId, Agent>,
    pub(crate) mail: Mailboxes,
    /// What the operator typed while the main agent works (#872).
    pub(crate) waiting: std::collections::VecDeque<steer::Waiting>,
    /// What was told for the prompt that comes next (#1043).
    told: Option<Box<crate::event::Attach>>,
    /// Session sites asked and not yet answered: the site and its deadline.
    pub(crate) sessions: BTreeMap<Consult, (Site, u64)>,
    /// A compaction in progress (#457).
    pub(crate) compacting: Option<compact::Compacting>,
    /// Session-scoped compaction spacing, cut IDs and no-room tracking (#1588).
    pub(crate) compact: compact::State,
    /// External mail awaiting its `mail-send` verdict (operator or program).
    pub(crate) sends: BTreeMap<Consult, mail::PendingSend>,
    /// Views queued by a step that returns a result.
    pub(crate) shown: Vec<View>,
    /// Who holds write on the shared tree (the main agent to begin with).
    pub(crate) writer: Option<AgentId>,
    /// The last tree number issued.
    pub(crate) last_tree: u64,
    /// Whether the host can give a child a tree of its own. Until it can,
    /// a spawn that asks for one is refused, never run in the shared tree.
    pub(crate) own_trees: bool,
    former_addresses: bool,
    /// Historical commands are reconstructed but never performed.
    pub(crate) replaying: bool,
    /// The operator queue (#546): the first request is the one shown.
    pub(crate) asks: Vec<ask::Open>,
    pub(crate) lit: Option<RequestId>,
    next_request: u64,
    /// The answers for the session, in one list (#1351).
    pub(crate) answers: Vec<approvals::held::Session>,
    /// The numbers the kernel reads this session's words as.
    pub(crate) names: crate::wants::Names,
    /// What each mode held without asking (#1297).
    unasked: Vec<approvals::unasked::Tally>,
    /// The work folders (#1293).
    pub(crate) work: Vec<approvals::work::Folder>,
    /// What was approved once, for the record (`/approvals`).
    pub(crate) once: Vec<crate::event::Granted>,
    next_approval: u64,
    next_work: u64,
    /// How long a request may wait; none waits for ever.
    ask_wait_ms: Option<u64>,
    /// The host's digest of a call (#547).
    pub(crate) digest: crate::digest::Digester,
    /// No operator at the terminal (a script or a pipe): a question is refused.
    no_operator: bool,
    pub(crate) standings: crate::standings::Standings,
    /// The mode in force; none yet is auto.
    mode: Option<writfold_core::native::approval::Mode>,
    /// The operator allowed open in this sitting, by the flag or the box.
    open_allowed: bool,
    /// The main turn that ended last had no model request left.
    ran_out: bool,
    /// Open/ended session goal state (`native::goal`, #1602).
    pub(crate) goal: goal::GoalHeld,
    /// Session background tasks (`native::task`, #989).
    pub(crate) tasks: tasks::TaskRoster,
    /// The mode the model last knew, where the operator has left it since.
    mode_known: Option<writfold_core::native::approval::Mode>,
    /// What a child gets and how many may live at once: the owner's
    /// defaults, unless a load test asks for a larger fleet.
    pub(crate) limits: Limits,
    /// Children whose turn ended and whose report waits for the journal's
    /// counts (#527).
    pub(crate) counting: BTreeMap<AgentId, report::Counting>,
    /// What a test host journaled: the released lines.
    #[cfg(test)]
    tape: Vec<report::Release>,
}

impl Engine {
    /// How many events were applied: the session's logical clock.
    pub fn applied(&self) -> u64 {
        self.applied
    }

    /// The size of an agent's context as its provider last reported it, in
    /// tokens, plus stated weight of pictures released since that response
    /// (#1593); zero after a compaction, until the next response or picture.
    pub fn context(&self, agent: AgentId) -> u64 {
        let state = self.agents.get(&agent);
        let reported = state.and_then(|s| s.context).unwrap_or(0);
        let pending = state.map_or(0, |s| s.life.pending_picture_tokens);
        reported.saturating_add(pending)
    }

    /// Every agent of the session, in identity order.
    pub fn agents(&self) -> Vec<AgentId> {
        self.agents.keys().copied().collect()
    }

    /// The phase of an agent's turn, for views and tests: while a model
    /// step's calls are in progress, the phase of the first call that is
    /// not answered.
    pub fn phase(&self, agent: AgentId) -> Option<Phase> {
        let state = self.agents.get(&agent)?;
        let first = state
            .batch
            .slots
            .iter()
            .take(state.batch.size)
            .find_map(|slot| match slot {
                writfold_core::native::batch::Slot::Live(phase) => Some(*phase),
                writfold_core::native::batch::Slot::Open
                | writfold_core::native::batch::Slot::Answered(_) => None,
            });
        Some(first.unwrap_or(state.turn.phase))
    }

    /// Apply one event.
    #[cfg(not(test))]
    pub fn step(&mut self, event: Event) -> Vec<Command> {
        self.step_raw(event)
    }

    pub(crate) fn step_raw(&mut self, event: Event) -> Vec<Command> {
        self.applied = self.applied.saturating_add(1);
        let mut out = Vec::new();
        match event {
            Event::Tick { now_ms } => self.tick(now_ms, &mut out),
            Event::TickBeside { now_ms, unasked } => {
                self.delay_sites(now_ms, &unasked);
                self.tick(now_ms, &mut out);
            }
            Event::Prompt {
                agent: a,
                text: t,
                blocks: b,
            } => self.prompted(a, t, b, &mut out),
            Event::Attach(attach) => self.told_attach(*attach),
            Event::Verdict {
                agent,
                site,
                consult,
                call,
                verdict,
            } => self.verdict(agent, site, consult, call, verdict, &mut out),
            Event::ModelText { agent, text } => self.text(agent, text, &mut out),
            Event::ModelCall { .. } | Event::ModelCalls { .. } => self.asked_event(event, &mut out),
            Event::ModelUsage { .. } | Event::ModelItems { .. } | Event::ItemsDropped { .. } => {
                self.accounted(event, &mut out)
            }
            Event::ModelFailed { agent, reason } => self.failed(agent, reason, &mut out),
            Event::ModelDone { agent } => self.done(agent, &mut out),
            Event::ToolReturned { call, outcome } => self.returned(call, outcome, &mut out),
            Event::Interrupt { agent } => {
                self.abort_mid_turn_cut(agent);
                self.drop_hold(agent, &mut out);
                self.interrupt(agent, &mut out);
            }
            Event::TakeBack => self.give_waiting_back(&mut out),
            Event::OperatorMail { from, id, to, text } => {
                self.operator_mail(from, id, to, text, &mut out)
            }
            step @ (Event::Compact { .. } | Event::Weighed { .. } | Event::Digested { .. }) => {
                self.compaction(step, &mut out)
            }
            Event::Rewind { agent, keep } => self.rewind(agent, keep, &mut out),
            Event::Rewound { agent, keep, done } => self.rewound(agent, keep, done, &mut out),
            Event::Cut { agent, cut } => self.cut_done(agent, cut, &mut out),
            Event::Sealed { agent, note } => self.sealed(agent, note, &mut out),
            Event::Profiles(list) => self.told_profiles(list),
            Event::Children(told) => self.told_children(*told),
            Event::Instructions(told) => self.told_instructions(told, &mut out),
            Event::Configure(setup) => self.configured(*setup, &mut out),
            Event::SessionStart => self.session_start(&mut out),
            Event::SessionEnd { how } => self.session_end(how, &mut out),
            given @ Event::OperatorAnswer { .. } => self.operator_answer(given, &mut out),
            Event::OperatorChose { request, choice } => {
                self.operator_chose(request, &choice, &mut out)
            }
            way @ (Event::ToolOutput { .. }
            | Event::WayOut { .. }
            | Event::Settled { .. }
            | Event::Loaded { .. }
            | Event::Uncertain(_)
            | Event::Work(_)
            | Event::OwedRenewed { .. }) => self.hosted(way, &mut out),
            given @ (Event::Mode(_) | Event::AllowOpen { .. }) => self.switched(given, &mut out),
            Event::Revoke { approval } => self.revoke(approval, &mut out),
            Event::ListApprovals => self.list_approvals(&mut out),
            Event::Starting { agent, call } => self.starting(agent, call, &mut out),
            Event::ShowModes => self.show_modes(&mut out),
            Event::Model(choice) => self.use_model(choice, &mut out),
            Event::AuthChanged { .. } => {}
            Event::Resumed => self.resumed(&mut out),
            Event::Counted { agent, tally } => self.counted(agent, tally, &mut out),
            Event::Goal { who, event } => self.apply_goal(who, event),
            Event::Task(ev) => self.apply_task(ev, &mut out),
        }
        self.start_waiting(&mut out);
        self.tidy_asks(&mut out);
        self.emit_presence(&mut out);
        out
    }

    /// The model's response is complete. A turn cannot settle while it still
    /// owns live background child turns (#1839): tell it what it owns so it
    /// can wait, stop, or hand over.
    fn done(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        if !self.agents.get(&agent).is_some_and(|s| s.batch.size == 0)
            || lifecycle::nudge_if_live_children(self, agent, out)
        {
            return;
        }
        let wait = self.fresh();
        self.advance(agent, Input::Done(wait), out);
    }

    fn text(&mut self, agent: AgentId, text: String, out: &mut Vec<Command>) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        if state.turn.phase != Phase::Model || state.batch.size != 0 {
            return;
        }
        state.last_text.push_str(&text);
        state.tail.push_str(&text);
        out.push(Command::Show(View::Text { agent, text }));
    }

    /// A response that failed or ended early is an uncertain turn: the
    /// operator is told why and the proved interrupt ends it. It is never
    /// a `ModelDone`, so the stop site never sees it as finished.
    fn failed(&mut self, agent: AgentId, reason: String, out: &mut Vec<Command>) {
        if self.phase(agent) != Some(Phase::Model) {
            return;
        }
        if agent != AgentId::MAIN {
            self.broke.insert(agent, reason.clone());
        }
        self.request_failed(agent, reason, out);
        self.interrupt(agent, out);
    }

    /// Give one input to an agent's turn and carry out what it answers.
    /// Calls are not the turn's: they are the batch's ([`calls`]).
    pub(crate) fn advance(&mut self, agent: AgentId, input: Input, out: &mut Vec<Command>) {
        let stop_limit = self.goal_stop_limit(agent);
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let (next, output) = crate::turn::step(state.turn, input, stop_limit);
        if output == Output::Reject {
            return;
        }
        state.turn = next;
        state.deadline = None;
        self.carry_out(agent, output, out);
    }

    /// Ask a site under the wait `consult`, with the deadline after which
    /// it is undecided. `pos` names the call of the step it is about; none
    /// is the turn's own wait (the prompt or the stop).
    pub(crate) fn consult(
        &mut self,
        agent: AgentId,
        pos: Option<usize>,
        site: Site,
        consult: Consult,
        out: &mut Vec<Command>,
    ) {
        let deadline_ms = self.now_ms.saturating_add(site.deadline_ms());
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let held = pos.and_then(|at| state.calls.get_mut(at));
        let held_said = held.as_ref().and_then(|held| held.child_said.clone());
        let (call, outcome) = match held {
            Some(held) => {
                held.deadline = Some(deadline_ms);
                (Some(held.call.clone()), held.outcome.clone())
            }
            None => {
                state.deadline = Some(deadline_ms);
                (None, None)
            }
        };
        out.push(Command::Consult {
            agent,
            site,
            consult,
            call,
            outcome,
            said: said::of(
                site,
                &state.last_text,
                state.prompt.as_ref().map(|(text, _)| text),
                held_said,
            ),
            deadline_ms,
        });
    }
}

#[cfg(test)]
pub(crate) mod tests;
