//! Carrying out what a turn's step answered, and feeding it verdicts.
use super::{Engine, awaited};
use crate::{
    event::{Command, Released, View},
    id::{AgentId, CallId, Consult},
    site::{Site, Verdict},
    tool::{Call, Kind},
    turn::{Ended, Input, Output, Phase},
};
use writfold_core::{
    guard::Decision,
    native::{budget, grants},
};

/// What a refusal is about, for its explanation.
#[derive(Clone, Copy)]
pub(super) enum Refused {
    /// A call refused before it ran, at this position of its step.
    Call(CallId, usize),
    /// The stop site: the turn continues with what is owed.
    Stop,
    Other,
}

/// The site that judges a call before it runs.
pub(super) fn gate(kind: Kind) -> Site {
    match kind {
        Kind::Skill => Site::SkillLoad,
        Kind::Spawn => Site::SubagentStart,
        Kind::Mail => Site::MailSend,
        Kind::Deliver => Site::Deliver,
        Kind::Publish => Site::Publish,
        Kind::Read | Kind::Write | Kind::Shell | Kind::Kb => Site::PreTool,
    }
}

impl Engine {
    /// The site an agent's turn is waiting on, if any.
    pub(crate) fn waiting_site(&self, agent: AgentId) -> Option<Site> {
        let state = self.agents.get(&agent)?;
        match state.turn.phase {
            Phase::Opening(_) => Some(Site::PromptSubmit),
            Phase::Stopping(_) => Some(Site::Stop),
            Phase::Idle
            | Phase::Model
            | Phase::Judging(..)
            | Phase::Asking(..)
            | Phase::Running(_)
            | Phase::Settling(..) => None,
        }
    }

    pub(crate) fn prompt(&mut self, agent: AgentId, text: String, out: &mut Vec<Command>) {
        if self.phase(agent) != Some(Phase::Idle) {
            return;
        }
        out.push(Command::Show(View::Prompt {
            agent,
            text: text.clone(),
        }));
        if let Some(state) = self.agents.get_mut(&agent) {
            state.prompt = Some(text);
            if state.parent.is_none() {
                // Each operator prompt starts the main agent's allowance
                // again; a child's was granted at its spawn.
                state.budget = budget::root(super::ROOT_FUEL, budget::DEFAULT_DEPTH);
            }
        }
        let wait = self.fresh();
        self.advance(agent, Input::Prompt(wait), out);
    }

    /// A site answered. An answer for a wait the turn is not in (another
    /// site, another call, or a wait it has moved past) changes nothing.
    pub(crate) fn verdict(
        &mut self,
        agent: AgentId,
        site: Site,
        consult: Consult,
        call: Option<CallId>,
        verdict: Verdict,
        out: &mut Vec<Command>,
    ) {
        if self.compact_verdict(site, consult, &verdict, out) {
            return;
        }
        if self.session_verdict(site, consult, &verdict, out) {
            return;
        }
        if self.mail_verdict(agent, site, consult, &verdict, out) {
            return;
        }
        if self.verdict_call(agent, site, consult, call, &verdict, out) {
            return;
        }
        if self.waiting_site(agent) != Some(site) {
            return;
        }
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        if awaited(state.turn.phase) != Some(consult) {
            return;
        }
        let passed = verdict.decision == Decision::Pass;
        let (input, refused) = match state.turn.phase {
            Phase::Opening(wait) => (Input::Prompted(wait, verdict.decision), Refused::Other),
            Phase::Stopping(wait) => (Input::StopJudged(wait, verdict.decision), Refused::Stop),
            Phase::Idle
            | Phase::Model
            | Phase::Judging(..)
            | Phase::Asking(..)
            | Phase::Running(_)
            | Phase::Settling(..) => return,
        };
        // The prompt reaches the model only once its site passed it.
        let asked = state.prompt.take();
        if let (true, Phase::Opening(_), Some(text)) = (passed, state.turn.phase, asked) {
            state.released.push(Released::Prompt { text });
        }
        self.inject(agent, &verdict, out);
        if !passed {
            self.explain(agent, site, refused, verdict, out);
        }
        self.advance(agent, input, out);
    }

    /// What a site says to put before the model.
    pub(super) fn inject(&mut self, agent: AgentId, verdict: &Verdict, out: &mut Vec<Command>) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        for row in &verdict.injected {
            state.released.push(Released::Note {
                source: row.source.clone(),
                text: row.text.clone(),
            });
            out.push(Command::Show(View::Injected {
                agent,
                source: row.source.clone(),
                text: row.text.clone(),
            }));
        }
    }

    /// Tell the model and the operator why, and what would meet it.
    pub(super) fn explain(
        &mut self,
        agent: AgentId,
        site: Site,
        refused: Refused,
        verdict: Verdict,
        out: &mut Vec<Command>,
    ) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let (call, head) = match refused {
            Refused::Call(id, pos) => {
                // The model reads it as the call's result, in call order.
                let held = state.calls.get_mut(pos);
                if let Some(held) = held {
                    held.refusal = Some((verdict.reason.clone(), verdict.fix.clone()));
                }
                let head = (state.calls.get(pos))
                    .map(|held| (held.call.tool.clone(), held.call.subject.clone()));
                (Some(id), head)
            }
            Refused::Stop => {
                let fix = verdict.fix.as_deref().unwrap_or("nothing named");
                state.released.push(Released::Note {
                    source: site.name().to_owned(),
                    text: format!("{}; next: {fix}", verdict.reason),
                });
                (None, None)
            }
            Refused::Other => (None, None),
        };
        out.push(Command::Show(View::Refused {
            agent,
            call,
            site,
            reason: verdict.reason,
            fix: verdict.fix,
            head,
            parts: verdict.parts.map(|parts| *parts),
        }));
    }

    /// Carry out one answer of the turn's step. A turn that is not in a
    /// call has only these: judge the prompt or the stop, ask the model, end.
    pub(crate) fn carry_out(&mut self, agent: AgentId, output: Output, out: &mut Vec<Command>) {
        match output {
            Output::Reject => {}
            Output::JudgePrompt(wait) | Output::JudgeStop(wait) => {
                if let Some(site) = self.waiting_site(agent) {
                    self.consult(agent, None, site, wait, out);
                }
            }
            Output::Request | Output::Continue => self.request(agent, out),
            Output::End(how) => self.ended(agent, how, out),
            // A call's answers belong to its batch position, never the turn.
            Output::Judge(..)
            | Output::Record(..)
            | Output::AskOperator(..)
            | Output::Dispatch(_)
            | Output::Release(_)
            | Output::Refuse(_) => {}
        }
    }

    /// Send the agent's next model request with everything released to it.
    pub(crate) fn request(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        // A request spends one of the agent's requests; with none left
        // the turn ends (`spent_never_requests`, #525).
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let (left, may) = budget::spend(state.budget);
        state.budget = left;
        if !may {
            state.spent = true;
            out.push(Command::Show(View::Notice {
                agent,
                text: "out of model requests: the turn ends".to_owned(),
            }));
            self.interrupt(agent, out);
            return;
        }
        let mail = self.mail.take(agent);
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let released = std::mem::take(&mut state.released);
        if mail.is_empty() {
            out.push(Command::Request { agent, released });
        } else {
            // `mail-deliver` sees each message before the request leaves.
            self.hold_mail(agent, mail, released, out);
        }
    }

    pub(super) fn ended(&mut self, agent: AgentId, how: Ended, out: &mut Vec<Command>) {
        out.push(Command::Show(View::TurnEnded { agent, how }));
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        state.calls.clear();
        let said = std::mem::take(&mut state.last_text);
        let stopped = std::mem::take(&mut state.stopped);
        let report = match how {
            Ended::Interrupted if std::mem::take(&mut state.spent) => {
                format!("out of model requests; its text so far: {said}")
            }
            Ended::Interrupted => stopped_report(&stopped, &said),
            _ => said,
        };
        let parent = state.parent;
        // The host's own line follows what the child said: counted from
        // its calls and the journal's events, never from its words.
        let report = match parent {
            Some(_) => format!("{report}\n{}", manifest(state, &stopped)),
            None => report,
        };
        state.finished = parent.is_some();
        if parent.is_some() {
            self.close_box(agent, out);
        }
        // Its own children end first, so what they return reaches it
        // before it returns its own to its parent.
        if how == Ended::Interrupted {
            self.interrupt_children(agent, out);
        }
        if let Some((parent_id, _)) = parent {
            self.give_back(agent, parent_id);
        }
        if let Some((parent, call)) = parent {
            self.child_returned((parent, call), (agent, how), report, out);
        }
    }
}

impl Engine {
    /// A child ended: its unspent requests go back to its parent, once
    /// (`refund_once`), and so does the plan effect if it was lent
    /// (`one_plan_writer`); the child's own copy is spent with its end.
    fn give_back(&mut self, agent: AgentId, parent_id: AgentId) {
        let Some(own) = self.agents.get(&agent) else {
            return;
        };
        let (kid, held) = (own.budget, own.grants);
        // The shared tree's write, if the child held it, returns to the
        // parent it was lent by.
        if self.writer == Some(agent) {
            self.writer = Some(parent_id);
        }
        let Some(parent) = self.agents.get_mut(&parent_id) else {
            return;
        };
        let (back, closed, _) = budget::refund(parent.budget, kid);
        parent.budget = back;
        parent.grants = grants::give_back(parent.grants, held);
        if let Some(own) = self.agents.get_mut(&agent) {
            own.budget = closed;
            own.grants.plan = false;
        }
    }
}

/// The host's line about a finished child: what it did, counted by the
/// engine. A call that was running when it was stopped is `uncertain`.
fn manifest(state: &super::Agent, stopped: &[Call]) -> String {
    let name = state.address.rsplit('/').next().unwrap_or("");
    let used = state.budget.granted.saturating_sub(state.budget.fuel);
    let stats = state.stats;
    let tokens = if state.tokens >= 1000 {
        format!("{}.{}k", state.tokens / 1000, state.tokens % 1000 / 100)
    } else {
        state.tokens.to_string()
    };
    format!(
        "agent={name} calls={} reads={} edits={} runs={} uncertain={} requests={used}/{} tokens={tokens}",
        stats.calls,
        stats.reads,
        stats.edits,
        stats.runs,
        stopped.len(),
        state.budget.granted
    )
}

/// What a stopped child's parent reads as its spawn call's result: that the
/// operator stopped it, one row for each call that was running (an intent
/// with no outcome, so the words are true by construction), then what the
/// child had said (#529).
fn stopped_report(stopped: &[Call], said: &str) -> String {
    let mut text = String::from("stopped by the operator");
    for call in stopped {
        text.push_str(&format!(
            "\n{}({}) was interrupted. Effects unknown. No result was recorded.",
            title(&call.tool),
            call.subject
        ));
    }
    if !said.is_empty() {
        text.push_str(&format!("\nits text so far: {said}"));
    }
    text
}

fn title(tool: &str) -> String {
    let mut letters = tool.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}
