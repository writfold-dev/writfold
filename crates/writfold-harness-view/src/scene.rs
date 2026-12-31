//! The scene: what the engine has shown so far, as blocks and agent rows.
use crate::{
    decide::escape,
    drawn::{drawn, reply},
};
use std::collections::{BTreeMap, BTreeSet};
use writfold_harness::engine::spawn_args::shown;
use writfold_harness::{
    did::Did,
    event::{Count, ModelChoice, Spent, View},
    id::{AgentId, CallId},
    turn::Ended,
};

mod agents;
mod asks;
mod calls;
mod goal;
mod heads;
pub(crate) use calls::PICTURE_PREFIX;
pub use calls::RUNS_LONG;
pub use calls::Unsure;
pub use calls::{ABANDONED, CLEARED, RECONCILED};
use heads::{called, host_head};
mod mail;
pub mod mode;
pub(crate) mod models;
mod opening;
pub mod wrong;
pub(crate) use opening::tone as opening_tone;
pub use opening::{NO_KB, NOT_REPO, Opening, SIGNED_OUT};
mod reply;
mod spent;
mod tasks;
mod types;
pub use asks::AskRow;
pub use tasks::TaskRow;
pub use types::{BlockKind, Fact, Phase, PromptPaste, Refusal};

/// One piece of the transcript.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Block {
    pub agent: AgentId,
    pub kind: BlockKind,
    pub call: Option<CallId>,
    /// The first line: a prompt, `Tool(subject)`, a refusal's reason.
    pub head: String,
    /// What streams in: model text, tool output.
    pub body: String,
    /// The closing line: a result's trailer, a refusal's fix.
    pub tail: String,
    /// Where a prompt names its picked paths (#1050).
    pub places: Vec<(usize, usize)>,
    /// Where a prompt names a character as text (#1461).
    pub named: Vec<(usize, usize)>,
    /// What a call did, as its tool stated it.
    pub did: Vec<Did>,
    pub failed: bool,
    /// Set on a refusal block.
    pub refusal: Option<Refusal>,
    /// The facts of a report, in order.
    pub facts: Vec<Fact>,
    /// What the operator answered to the request about this call.
    pub answer: Option<String>,
    /// Whether the block can still change. A closed block never reopens.
    pub open: bool,
    /// Bumped on every change, so a layout can be reused while it holds.
    pub rev: u32,
    /// How many output lines the body holds, kept as they stream so a
    /// layout never has to count them.
    pub lines: usize,
    /// While a call runs: `(first_seen_ms, whole_seconds_elapsed)`.
    pub ran: Option<(u64, u64)>,
    /// Text painted from the wire (`View::Delta`) that the engine's own
    /// `View::Text` has not yet replaced.
    pub live: bool,
    /// The colours of the code it holds.
    pub colour: colour::Colouring,
    /// Original prompt text and pasted blocks when this prompt holds long pastes (#1467).
    pub paste: Option<PromptPaste>,
}

/// One agent's status row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentRow {
    pub agent: AgentId,
    pub parent: Option<AgentId>,
    pub name: String,
    pub status: String,
    pub active: bool,
    /// Tokens the agent has used, once its model has reported them.
    pub tokens: Option<u64>,
    /// Its requests, and the sums the provider reported (`/usage`).
    pub spent: Spent,
    /// Reported input tokens of its first answered response (#1066).
    pub first_input: Option<u64>,
    /// The tokens its context held at its last response; not known before
    /// one, and not after a cut until the next.
    pub context: Option<u64>,
    /// How its last turn ended, while it is not at work.
    pub ended: Option<Ended>,
    /// A child whose turn has ended (or whose parent's turn ended): its row is
    /// no longer shown in the live fleet strip (#1906).
    pub retired: bool,
    /// Mail queued for this agent and not yet carried by a request.
    pub mail: u32,
    /// The tokens it had used when its turn began.
    pub before: u64,
    /// When it was first seen and when its turn ended, by the edge's clock.
    pub began: Option<u64>,
    pub stopped: Option<u64>,
    /// Newest statement of limits from this agent's responses (#1126).
    pub limits: Option<(u64, writfold_harness::event::Stated)>,
}

/// Start-time metadata used by the session-start card and model-change rows (#984).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StartMeta {
    pub(crate) opened_with: String,
    pub now: Option<i64>,
    pub head: Option<String>,
}

/// Everything shown.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Scene {
    pub blocks: Vec<Block>,
    pub agents: Vec<AgentRow>,
    /// Background tasks shown under the agent rows (#950).
    pub tasks: Vec<TaskRow>,
    /// Canonical 5-word presence from `Engine::session_presence` (#950, #1604).
    pub presence: writfold_harness::event::SessionPresence,
    /// The requests waiting for the operator, the first shown (#551).
    pub asks: Vec<AskRow>,
    /// The approvals given, those in force and those spent (`/approvals`).
    pub approvals: Vec<writfold_harness::event::Granted>,
    /// The work folders besides the work tree (#1293).
    pub work: Vec<String>,
    /// The model the operator chose in this session, if any (#848).
    pub model: Option<ModelChoice>,
    /// What the row of a choice that was sent ends with, until the session
    /// says the choice (#1382).
    pub kept: Option<(ModelChoice, String)>,
    /// Opening model, wall clock, and Git HEAD for start rows (#984).
    pub start_meta: StartMeta,
    /// The model each agent's requests name, and who named it (#976).
    models: BTreeMap<AgentId, (ModelChoice, writfold_harness::children::Source)>,
    /// The newest statement of limits, with the agent and its request's
    /// number (#881).
    pub limits: Option<(AgentId, u64, writfold_harness::event::Stated)>,
    /// What was used on each model, by its ID.
    pub by_model: BTreeMap<String, Spent>,
    /// The model of the main agent's last request that was counted (#1130).
    main_ran: Option<ModelChoice>,
    /// The branch the work tree is on (#560).
    pub branch: Option<String>,
    /// How the work tree stands against `HEAD` (#949).
    pub tree: writfold_harness::event::Tree,
    /// The mode in force and where Shift+Tab goes; the status line names it.
    pub mode: Option<writfold_harness::event::ModeShown>,
    /// The mode Shift+Tab last asked for, and the presses not yet answered.
    switching: std::cell::Cell<Option<(writfold_harness::event::Mode, u32)>>,
    /// The prompts submitted to the main agent, in order, with their paste
    /// blocks: what a rewind offers (#454, #1466).
    pub prompts: Vec<(String, Vec<writfold_harness::event::PasteBlock>)>,
    /// What the operator typed that waits for the next request (#872, #1466).
    pub waiting: Vec<(String, Vec<writfold_harness::event::PasteBlock>)>,
    /// The start is taking a while (#927).
    pub starting: bool,
    /// Words that were not sent, until the loop puts them in the editor.
    pub given_back: Option<(String, Vec<writfold_harness::event::PasteBlock>)>,
    /// Each agent's last refused stop this turn: what an unsettled end
    /// still owes, kept in its status after the turn.
    owed: Vec<(AgentId, String)>,
    /// The open goal and its remaining model requests (#1600, #1602).
    goal: Option<(crate::goal::Stated, u64)>,
    /// The turns and the `kb` and `run` calls that have ended, and those
    /// calls while they are open.
    ends: u64,
    ran: BTreeSet<CallId>,
    /// The main turn's refused stops, and whether that turn ended.
    early: (usize, bool),
    /// The skills the main agent holds, by ID (`/skills`).
    pub loaded: BTreeSet<String>,
    /// The agents whose last request failed, until their turn ends.
    broke: BTreeSet<AgentId>,
    /// The allowance the main turn that ended last had used up (#1581).
    pub(crate) out_of_requests: Option<u64>,
    /// The requests that failed: whose, the number and why.
    pub failed: Vec<(AgentId, u64, String)>,
    /// Calls running when a stop or a resume ended them: intent, no outcome.
    uncertain: Vec<Unsure>,
    /// The calls a resume reconciled or the operator abandoned, each with
    /// the trailer that says so: none of them is uncertain (#1539, #1542).
    settled: BTreeMap<CallId, String>,
    /// The calls asked about, by request, and the answers not yet on a block.
    answers: asks::Answers,
    /// The sitting's permission requests by number: the rung each asked for.
    pub(crate) asked: BTreeMap<u64, String>,
    /// The edge's clock, and when the main agent's turn began by it.
    now_ms: u64,
    turn_since: Option<u64>,
    /// What the agent rows were painted with this turn (#1130).
    pub(crate) held: crate::rows::Painted,
}

fn ended(how: Ended) -> &'static str {
    match how {
        Ended::Settled => "done",
        Ended::Unsettled => "ended with work owed",
        Ended::Declined => "prompt refused",
        Ended::Held => "stopped: a result could not be recorded",
        Ended::Interrupted => "stopped by you",
    }
}

fn block(agent: AgentId, kind: BlockKind, head: String, open: bool) -> Block {
    Block {
        places: Vec::new(),
        named: Vec::new(),
        agent,
        kind,
        call: None,
        head,
        body: String::new(),
        tail: String::new(),
        did: Vec::new(),
        failed: false,
        refusal: None,
        answer: None,
        facts: Vec::new(),
        open,
        rev: 0,
        lines: 0,
        ran: None,
        live: false,
        colour: Default::default(),
        paste: None,
    }
}

impl Scene {
    fn push(&mut self, block: Block) {
        self.close_text(block.agent);
        self.blocks.push(block);
    }

    /// An agent's streaming text ends when anything else of its happens.
    fn close_text(&mut self, agent: AgentId) {
        for block in &mut self.blocks {
            if block.agent == agent && block.kind == BlockKind::Text && block.open {
                block.open = false;
                block.rev = block.rev.wrapping_add(1);
            }
        }
    }

    fn status(&mut self, agent: AgentId, status: String, active: bool) {
        if let Some(row) = self.agents.iter_mut().find(|row| row.agent == agent) {
            row.status = status;
            if active && !row.active {
                row.before = row.tokens.unwrap_or(0);
                row.stopped = None;
            }
            row.active = active;
            if active {
                row.ended = None;
                row.retired = false;
            }
        }
    }

    fn injected(&mut self, agent: AgentId, source: &str, text: &str) {
        if self.goal_row(agent, source, text) {
            return;
        }
        if calls::picture_host_row(self, agent, source, text) {
            return;
        }
        let (source, text) = (&escape(source), &drawn(text));
        self.holds(agent, source.strip_prefix("skill:"));
        let mut fresh = block(agent, BlockKind::Host, host_head(source), false);
        let told = (start::instructions(text))
            .filter(|_| source == writfold_harness::instructions::SOURCE)
            .map(|(head, rows, trailer)| {
                fresh.head = head;
                (rows, trailer)
            });
        match told.or_else(|| {
            start::split_with(text, self.start_meta.now, self.start_meta.head.as_deref())
                .filter(|_| source == start::SOURCE)
        }) {
            Some((summary, trailer)) => {
                fresh.body = summary;
                fresh.tail = trailer;
            }
            None => fresh.body = text.to_owned(),
        }
        fresh.lines = fresh.body.split('\n').count();
        self.push(fresh);
    }

    /// An agent's turn ended. A child retires from the live fleet immediately
    /// (#1906), and a root's end retires any remaining child rows.
    fn ended(&mut self, agent: AgentId, how: Ended) {
        let root = self
            .agents
            .iter()
            .any(|row| row.agent == agent && row.parent.is_none());
        for row in &mut self.agents {
            if row.agent == agent {
                row.ended = Some(how);
                if row.parent.is_some() {
                    row.retired = true;
                }
            }
            if root && row.parent.is_some() {
                row.retired = true;
            }
        }
    }

    /// What the policy says the stop owes now, read after a call settled:
    /// replaces what the last refused stop said.
    fn owes_now(&mut self, agent: AgentId, what: Option<&str>) {
        self.owed.retain(|(who, _)| *who != agent);
        if let Some(what) = what {
            self.owed.push((agent, what.to_owned()));
        }
    }

    /// What the agent's turn still owes: the last refused stop's open
    /// step, until the next prompt or a settled end.
    pub fn owes(&self, agent: AgentId) -> Option<&str> {
        let (_, what) = self.owed.iter().find(|(who, _)| *who == agent)?;
        Some(what.as_str())
    }

    /// Each agent that owes a step, with the step.
    pub fn owing(&self) -> impl Iterator<Item = (AgentId, &str)> {
        (self.owed.iter()).map(|(agent, what)| (*agent, what.as_str()))
    }

    /// How many calls ended without an outcome.
    pub fn uncertain(&self) -> usize {
        self.uncertain.len()
    }

    /// Those calls, for `/status`.
    pub fn unsure(&self) -> &[Unsure] {
        &self.uncertain
    }

    /// The count was carried into this sitting, or ended (#972).
    fn counted(&mut self, count: Count) {
        match count {
            Count::Carried => self.uncertain.iter_mut().for_each(|one| one.earlier = true),
            Count::Dismissed => self.uncertain.clear(),
            // The call leaves the list by its own view, [`View::Reconciled`].
            Count::Filed { .. } => {}
        }
    }

    /// Whether the agent has a turn at work now.
    pub fn working(&self, agent: AgentId) -> bool {
        (self.agents.iter()).any(|row| row.agent == agent && row.active)
    }

    /// What the main agent's turn is at, for the line over the prompt.
    pub fn phase(&self) -> Phase {
        if self.starting {
            return Phase::Starting;
        }
        if !self.asks.is_empty() {
            return Phase::Asking;
        }
        let mut open = (self.blocks.iter().rev())
            .take_while(|block| block.kind != BlockKind::Prompt)
            .filter(|block| block.agent == AgentId::MAIN && block.open);
        match open.next().map(|block| block.kind) {
            Some(BlockKind::Text) => Phase::Writing,
            Some(BlockKind::Call) => Phase::Running,
            _ => Phase::Thinking,
        }
    }

    /// A turn ended: what is owed settles or is named in the status.
    fn turn_ended(&mut self, agent: AgentId, how: Ended) {
        self.ends = self.ends.wrapping_add(1);
        self.close_text(agent);
        if how == Ended::Settled {
            self.owed.retain(|(who, _)| *who != agent);
        }
        let owed = (self.owed.iter()).find(|(who, _)| *who == agent);
        // A request the provider refused ends a turn as a stop does, and
        // nobody stopped it.
        let broke = self.broke.remove(&agent) && how == Ended::Interrupted;
        let out = (self.out_of_requests).filter(|_| agent == AgentId::MAIN);
        let goal = how == Ended::Unsettled && self.goal.is_some();
        self.early.1 |= agent == AgentId::MAIN;
        let status = match (how, owed) {
            _ if broke => "failed".to_owned(),
            _ if out.is_some() => match self.goal.is_some() {
                true => crate::closing::goal_out_of_requests(out.unwrap_or_default()),
                false => crate::closing::out_of_requests(out.unwrap_or_default()),
            },
            (Ended::Unsettled, Some((_, what))) => format!("{}; next: {what}", ended(how)),
            (Ended::Unsettled, None) if goal => "ended with the goal open".to_owned(),
            _ => ended(how).to_owned(),
        };
        self.status(agent, status, false);
        self.ended(agent, how);
    }

    /// A message goes back to the editor, after one that already does.
    fn gave_back(&mut self, text: &str, blocks: &[writfold_harness::event::PasteBlock]) {
        self.given_back = Some(match self.given_back.take() {
            Some((before, before_blocks)) => writfold_harness::event::join_prompts(&[
                (before, before_blocks),
                (text.to_owned(), blocks.to_vec()),
            ]),
            None => (text.to_owned(), blocks.to_vec()),
        });
    }

    /// Apply one change from the engine.
    pub fn apply(&mut self, view: &View) {
        match view {
            View::AgentModel {
                agent,
                choice,
                source,
            } => self.agent_model(*agent, choice, *source),
            View::AgentAdded {
                agent,
                parent,
                name,
            } => self.added(*agent, *parent, &escape(&shown(*parent, name))),
            View::Owes { agent, what } => {
                self.owes_now(*agent, what.as_deref().map(drawn).as_deref());
            }
            View::Mode(shown) => self.moded(*shown),
            // The `/mode` screen is the host's (#1435): no part of the scene.
            View::Modes(_) => {}
            View::Usage { .. } | View::Limits { .. } => self.responded(view),
            View::Loaded { skill, text } => self.operator_loaded(skill, text),
            View::RequestFailed {
                agent,
                request,
                reason,
            } => self.request_failed(*agent, *request, reason),
            // A ref name may hold any character Git allows: shown escaped.
            View::Model(choice) => self.chose(choice),
            View::Uncertain(count) => self.counted(count.clone()),
            View::Tree(tree) => self.tree = *tree,
            View::OutOfRequests(allowance) => self.out_of_requests = Some(*allowance),
            View::Ran(agent, line) => self.ran(*agent, line),
            View::Branch(name) => self.branch = name.as_deref().map(escape),
            View::Reconciled { call, receipt } => self.reconciled(*call, receipt),
            View::Abandoned(call) => self.settle(*call, calls::ABANDONED.to_owned()),
            View::Cleared(call) => self.settle(*call, calls::CLEARED.to_owned()),
            View::MailQueued { .. }
            | View::MailDelivered { .. }
            | View::MailBounced { .. }
            | View::MailRefused { .. } => self.mail(view),
            View::AgentStatus { agent, status } => self.status(*agent, escape(status), true),
            View::Prompt {
                agent,
                text,
                places,
                blocks,
            } => self.prompted(*agent, text, places, blocks),
            View::Text { agent, text } => self.text(*agent, &reply(text)),
            View::Waiting { texts, blocks } => self.waiting = waiting_entries(texts, blocks),
            View::GivenBack { text, blocks } => self.gave_back(text, blocks),
            View::Delta { agent, text } => self.delta(*agent, &drawn(text)),
            View::CallStarted { .. } | View::CallOutput { .. } | View::CallFinished { .. } => {
                calls::apply_call_view(self, view);
            }
            View::Refused { .. } => self.refused_view(view),
            View::Notice { agent, text } => {
                self.push(block(*agent, BlockKind::Notice, drawn(text), false));
            }
            View::Injected {
                agent,
                source,
                text,
            } => self.injected(*agent, source, text),
            View::TurnEnded { agent, how } => self.agent_done(*agent, *how),
            View::Compacted { agent, cut } => self.compacted(*agent, cut),
            View::Rewound { agent, keep } => self.rewound(*agent, *keep),
            View::Asked { .. } | View::Closed { .. } => self.ask_view(view),
            View::Approvals { .. } | View::Work { .. } => self.ask_view(view),
            View::Task(ev) => self.task_view(ev),
        }
    }
}

fn waiting_entries(
    texts: &[String],
    blocks: &[Vec<writfold_harness::event::PasteBlock>],
) -> Vec<(String, Vec<writfold_harness::event::PasteBlock>)> {
    texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let b = blocks.get(i).cloned().unwrap_or_default();
            if b.is_empty() {
                (crate::inert::shown(text, "    ", &[]).text, b)
            } else {
                (text.clone(), b)
            }
        })
        .collect()
}

pub mod colour;
mod rewind;
pub mod start;
#[cfg(test)]
mod tests;
