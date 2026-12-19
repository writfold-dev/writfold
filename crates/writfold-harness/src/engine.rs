//! The engine: session state, and the one function that changes it.
//!
//! [`Engine::step`] is the only `&mut` entry point. It applies one
//! [`Event`] and returns the [`Command`]s that follow. It reads no clock:
//! time is the last `Tick` it was given. Each agent's turn is advanced by
//! [`crate::turn::step`] and by nothing else, so a call is dispatched only
//! where that function says `Dispatch`.
use crate::{
    bus::{Envelope, Mailboxes},
    event::{Command, Event, Released, View},
    id::{AgentId, CallId, Consult},
    site::Site,
    tool::{Call, Kind, Outcome, Status},
    turn::{Input, Output, Phase, Turn},
};
use std::collections::BTreeMap;

mod agents;
mod mail;

pub use agents::Permit;
mod turns;

/// How often one turn may continue past a blocked stop; the next blocked
/// stop ends it `Unsettled` (`stop_bounded`, #464). The harness's only
/// bound: a stop rule's own `limit` is for Claude Code's hook and is not
/// read here, since each stop asks Core's rules afresh (#467).
pub const STOP_LIMIT: u8 = 2;

/// The trailer of a call that was running when its turn was interrupted.
pub const UNCERTAIN: &str = "# uncertain: the turn was interrupted while this call ran; whether it took effect is not known and nothing was recorded";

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
}

/// One agent's state.
#[derive(Debug)]
pub(crate) struct Agent {
    /// The path the host assigned: `main`, `main/reviewer`,
    /// `main/reviewer#2`. Mail is routed by it, never by `name`.
    pub address: String,
    /// A child whose turn has ended for good.
    pub finished: bool,
    /// The next request, waiting for `mail-deliver`.
    pub hold: Option<Hold>,
    /// The parent agent and the spawn call this agent answers.
    pub parent: Option<(AgentId, CallId)>,
    pub turn: Turn,
    /// The call being judged, run or settled.
    pub pending: Option<Call>,
    /// A returned outcome waiting for its record.
    pub outcome: Option<Outcome>,
    /// What the next model request will carry.
    pub released: Vec<Released>,
    /// When the site being waited on becomes undecided.
    pub deadline: Option<u64>,
    /// The agent's last text: a child's report to its parent.
    pub last_text: String,
    /// Tokens the provider reported for this agent so far.
    pub tokens: u64,
    /// The prompt submitted and not yet passed by its site.
    pub prompt: Option<String>,
    /// Calls that were running when this agent's turn was interrupted:
    /// intent, no outcome (#529). Reported to the parent when the turn
    /// ends, and counted by the engine.
    pub stopped: Vec<Call>,
}

/// A session's state.
#[derive(Debug, Default)]
pub struct Engine {
    now_ms: u64,
    applied: u64,
    next_call: u64,
    next_consult: u64,
    next_agent: u32,
    /// Which agent each call belongs to.
    owners: BTreeMap<CallId, AgentId>,
    pub(crate) agents: BTreeMap<AgentId, Agent>,
    pub(crate) mail: Mailboxes,
    /// The operator's mail awaiting its `mail-send` verdict: the child,
    /// the text and the deadline.
    pub(crate) sends: BTreeMap<Consult, (AgentId, String, u64)>,
    /// Views queued by a step that returns a result.
    pub(crate) shown: Vec<View>,
}

impl Engine {
    /// A session with its main agent.
    pub fn new() -> (Self, Vec<Command>) {
        let mut engine = Engine::default();
        let (_, commands) = engine.add_agent("main", None);
        (engine, commands)
    }

    /// How many events were applied: the session's logical clock.
    pub fn applied(&self) -> u64 {
        self.applied
    }

    pub fn now_ms(&self) -> u64 {
        self.now_ms
    }

    /// Every agent of the session, in identity order.
    pub fn agents(&self) -> Vec<AgentId> {
        self.agents.keys().copied().collect()
    }

    /// The phase of an agent's turn, for views and tests.
    pub fn phase(&self, agent: AgentId) -> Option<Phase> {
        self.agents.get(&agent).map(|state| state.turn.phase)
    }

    /// Apply one event.
    pub fn step(&mut self, event: Event) -> Vec<Command> {
        self.applied = self.applied.saturating_add(1);
        let mut out = Vec::new();
        match event {
            Event::Tick { now_ms } => self.tick(now_ms, &mut out),
            Event::Prompt { agent, text } => self.prompt(agent, text, &mut out),
            Event::Verdict {
                agent,
                site,
                consult,
                call,
                verdict,
            } => self.verdict(agent, site, consult, call, verdict, &mut out),
            Event::ModelText { agent, text } => self.text(agent, text, &mut out),
            Event::ModelCall {
                agent,
                tool,
                kind,
                subject,
                args,
            } => self.wants(agent, tool, kind, subject, args, &mut out),
            Event::ModelUsage { agent, tokens } => self.usage(agent, tokens, &mut out),
            Event::ModelFailed { agent, reason } => self.failed(agent, reason, &mut out),
            Event::ModelDone { agent } => {
                let wait = self.fresh();
                self.advance(agent, Input::Done(wait), &mut out);
            }
            Event::ToolOutput { call, chunk } => {
                out.push(Command::Show(View::CallOutput { call, chunk }))
            }
            Event::ToolReturned { call, outcome } => self.returned(call, outcome, &mut out),
            Event::Interrupt { agent } => {
                self.drop_hold(agent, &mut out);
                self.advance(agent, Input::Interrupt, &mut out);
            }
            Event::OperatorMail { to, text } => self.operator_mail(to, text, &mut out),
        }
        out
    }

    /// Time moves forward only. Every site past its deadline is undecided.
    fn tick(&mut self, now_ms: u64, out: &mut Vec<Command>) {
        self.now_ms = self.now_ms.max(now_ms);
        self.expire_sends(out);
        let late: Vec<AgentId> = self
            .agents
            .iter()
            .filter(|(_, state)| state.deadline.is_some_and(|at| at <= self.now_ms))
            .map(|(id, _)| *id)
            .collect();
        for agent in late {
            if self.expire_hold(agent, out) {
                continue;
            }
            let Some(wait) = self.phase(agent).and_then(awaited) else {
                continue;
            };
            if let Some(site) = self.waiting_site(agent) {
                out.push(Command::Show(View::Refused {
                    agent,
                    call: None,
                    site,
                    reason: crate::site::Verdict::expired(site).reason,
                    fix: None,
                    head: None,
                    parts: None,
                }));
            }
            self.advance(agent, Input::Expired(wait), out);
        }
    }

    fn text(&mut self, agent: AgentId, text: String, out: &mut Vec<Command>) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        if state.turn.phase != Phase::Model {
            return;
        }
        state.last_text.push_str(&text);
        out.push(Command::Show(View::Text { agent, text }));
    }

    /// Accounting only: no turn input, so it counts in any phase.
    fn usage(&mut self, agent: AgentId, tokens: u64, out: &mut Vec<Command>) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        state.tokens = state.tokens.saturating_add(tokens);
        out.push(Command::Show(View::Usage {
            agent,
            tokens: state.tokens,
        }));
    }

    /// A response that failed or ended early is an uncertain turn: the
    /// operator is told why and the proved interrupt ends it. It is never
    /// a `ModelDone`, so the stop site never sees it as finished.
    fn failed(&mut self, agent: AgentId, reason: String, out: &mut Vec<Command>) {
        if self.phase(agent) != Some(Phase::Model) {
            return;
        }
        out.push(Command::Show(View::Notice {
            agent,
            text: format!("the model's response failed: {reason}"),
        }));
        self.advance(agent, Input::Interrupt, out);
    }

    fn wants(
        &mut self,
        agent: AgentId,
        tool: String,
        kind: Kind,
        subject: String,
        args: String,
        out: &mut Vec<Command>,
    ) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        if state.turn.phase != Phase::Model {
            return;
        }
        self.next_call = self.next_call.saturating_add(1);
        self.owners.insert(CallId(self.next_call), agent);
        state.pending = Some(Call {
            id: CallId(self.next_call),
            agent,
            tool,
            kind,
            subject,
            args,
        });
        let wait = self.fresh();
        self.advance(agent, Input::Wants(CallId(self.next_call), wait), out);
    }

    /// Give one input to an agent's turn and carry out what it answers.
    pub(crate) fn advance(&mut self, agent: AgentId, input: Input, out: &mut Vec<Command>) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let was = state.turn.phase;
        let interrupt = matches!(input, Input::Interrupt);
        let (next, output) = crate::turn::step(state.turn, input, STOP_LIMIT);
        if output == Output::Reject {
            return;
        }
        // A call interrupted while it ran: its effect is not known, and
        // the edge is told to end the work (#529).
        let stopped = match (interrupt, was) {
            (true, Phase::Running(call)) => state.pending.clone().map(|held| (call, held)),
            _ => None,
        };
        if let Some((call, held)) = &stopped {
            out.push(Command::Show(View::CallFinished {
                call: *call,
                status: Status::Error,
                trailer: UNCERTAIN.to_owned(),
            }));
            state.stopped.push(held.clone());
        }
        state.turn = next;
        state.deadline = None;
        if let Some((_, held)) = stopped {
            // Spawn and mail have no process: the children end by the
            // cascade, and mail is posted at once.
            if !matches!(held.kind, Kind::Spawn | Kind::Mail) {
                out.push(Command::Cancel { call: held });
            }
        }
        self.carry_out(agent, output, out);
    }

    /// A fresh token for one wait on a site, never given before in this
    /// session.
    pub(crate) fn fresh(&mut self) -> Consult {
        self.next_consult = self.next_consult.saturating_add(1);
        Consult(self.next_consult)
    }

    /// Ask a site under the wait `consult`, with the deadline after which
    /// it is undecided.
    pub(crate) fn consult(
        &mut self,
        agent: AgentId,
        site: Site,
        consult: Consult,
        out: &mut Vec<Command>,
    ) {
        let deadline_ms = self.now_ms.saturating_add(site.deadline_ms());
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        state.deadline = Some(deadline_ms);
        out.push(Command::Consult {
            agent,
            site,
            consult,
            call: state.pending.clone(),
            outcome: state.outcome.clone(),
            said: match site {
                Site::Stop => Some(state.last_text.clone()),
                Site::PromptSubmit => state.prompt.clone(),
                _ => None,
            },
            deadline_ms,
        });
    }
}

/// The token of the wait a phase is in, if it waits on a site.
pub(crate) fn awaited(phase: Phase) -> Option<Consult> {
    match phase {
        Phase::Opening(wait)
        | Phase::Judging(_, wait)
        | Phase::Settling(_, wait)
        | Phase::Stopping(wait) => Some(wait),
        Phase::Idle | Phase::Model | Phase::Running(_) => None,
    }
}

#[cfg(test)]
mod tests;
