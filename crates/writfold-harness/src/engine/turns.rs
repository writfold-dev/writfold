//! Carrying out what a turn's step answered, and feeding it verdicts.
use super::Engine;
use super::report::Counting;
use super::report::Tally;
use super::steer::Waiting;
use crate::{
    event::{Command, Released, View},
    id::{AgentId, CallId, Consult},
    site::{Site, Verdict},
    tool::Kind,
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
pub(super) fn gate(call: &crate::tool::Call) -> Site {
    // A commit or a push typed into `run` is judged where a publish is.
    if crate::standings::reaches(call).contains(&crate::standings::Reach::Publish) {
        return Site::Publish;
    }
    match call.kind {
        Kind::Skill => Site::SkillLoad,
        Kind::Spawn => Site::SubagentStart,
        Kind::Mail => Site::MailSend,
        Kind::Deliver => Site::Deliver,
        Kind::Publish => Site::Publish,
        Kind::Read | Kind::Write | Kind::Shell | Kind::Kb | Kind::Ask | Kind::Web => Site::PreTool,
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

    pub(super) fn prompt(&mut self, agent: AgentId, message: Waiting, out: &mut Vec<Command>) {
        if agent == AgentId::MAIN && !self.free() {
            self.wait(message, out);
            return;
        }
        if self.phase(agent) != Some(Phase::Idle) {
            return;
        }
        let text = message.text;
        out.push(Command::Show(View::Prompt {
            agent,
            text: text.clone(),
            places: super::attach::places(&message.brings),
        }));
        if let Some(state) = self.agents.get_mut(&agent) {
            state.prompts.push((text.clone(), false));
            state.prompt = Some(text);
            state.prompt_brings = message.brings;
            if state.parent.is_none() {
                // Each operator prompt starts the main agent's allowance
                // again; a child's was granted at its spawn.
                state.budget = budget::root(self.limits.root_fuel, budget::DEFAULT_DEPTH);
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
        mut verdict: Verdict,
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
            Phase::Stopping(wait) => (
                super::carried::stop_input(state, wait, &mut verdict),
                Refused::Stop,
            ),
            Phase::Idle
            | Phase::Model
            | Phase::Judging(..)
            | Phase::Asking(..)
            | Phase::Running(_)
            | Phase::Settling(..) => return,
        };
        // The prompt reaches the model only once its site passed it.
        let opening = matches!(state.turn.phase, Phase::Opening(_));
        let asked = state.prompt.take().filter(|_| opening);
        if passed && let Some(text) = &asked {
            state.released.push(Released::Prompt { text: text.clone() });
            if let Some(last) = state.prompts.last_mut() {
                last.1 = true;
            }
        }
        if matches!(state.turn.phase, Phase::Stopping(_)) {
            state.owed = (!passed).then(|| verdict.fix.clone().unwrap_or(verdict.reason.clone()));
        }
        self.inject(agent, &verdict, out);
        self.opened_with(agent, passed && asked.is_some(), out);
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
                state.released.push(super::carried::told(site, &verdict));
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
        let steered = if agent == AgentId::MAIN && !self.waiting.is_empty() {
            self.take_waiting()
        } else {
            Vec::new()
        };
        if !steered.is_empty() {
            out.push(Command::Show(View::Waiting { texts: Vec::new() }));
        }
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        if !steered.is_empty() {
            // The operator's word starts the allowance again, as a prompt does.
            state.budget = budget::root(self.limits.root_fuel, budget::DEFAULT_DEPTH);
        }
        // A request that waited behind a picked file was spent already.
        let (left, may) = match std::mem::take(&mut state.paid) {
            true => (state.budget, true),
            false => budget::spend(state.budget),
        };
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
        let mut mail = self.mail.take(agent);
        mail.extend(steered);
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let released = std::mem::take(&mut state.released);
        if mail.is_empty() {
            self.send_request(agent, released, out);
        } else {
            // `mail-deliver` sees each message before the request leaves.
            self.hold_mail(agent, mail, released, out);
        }
    }

    pub(super) fn ended(&mut self, agent: AgentId, how: Ended, out: &mut Vec<Command>) {
        out.push(Command::Show(View::TurnEnded { agent, how }));
        self.drop_brought(agent);
        self.keep_owed(agent, how);
        // A child with a tree of its own is sealed first: what it wrote
        // there becomes a commit its report names (#526).
        let own = self
            .agents
            .get_mut(&agent)
            .filter(|state| matches!(state.tree, super::Tree::Own(_)) && state.sealed.is_none());
        if let Some(state) = own {
            state.sealing = Some(how);
            out.push(Command::Seal { agent });
            return;
        }
        self.report_end(agent, how, out);
    }

    /// The edge sealed a child's tree: its report can be made.
    pub(super) fn sealed(&mut self, agent: AgentId, note: String, out: &mut Vec<Command>) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let Some(how) = state.sealing.take() else {
            return;
        };
        state.sealed = Some(note);
        self.report_end(agent, how, out);
    }

    fn report_end(&mut self, agent: AgentId, how: Ended, out: &mut Vec<Command>) {
        let broke = self.broke.remove(&agent);
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        state.calls.clear();
        state.last_text.clear();
        let mut tail = std::mem::take(&mut state.tail);
        let before = std::mem::take(&mut state.said_before);
        if tail.is_empty() && how == Ended::Interrupted {
            tail = before;
        }
        let stopped = std::mem::take(&mut state.stopped);
        let spent = how == Ended::Interrupted && std::mem::take(&mut state.spent);
        let mut notes: Vec<String> = stopped.iter().map(super::report::stopped_note).collect();
        notes.extend(state.sealed.clone().filter(|note| !note.is_empty()));
        // A child whose stop was still refused when its bound ran out says
        // what it still owed (#725): the parent reads it in the report.
        if how == Ended::Unsettled
            && let Some(owed) = state.owed.take()
        {
            notes.push(format!("it ended with its stop still owing: {owed}"));
        }
        let name = state
            .address
            .rsplit('/')
            .next()
            .unwrap_or("main")
            .to_owned();
        let budget = state.budget;
        let counting = Counting {
            name,
            how,
            spent,
            notes,
            message: tail,
            broke,
            requests: (
                budget
                    .granted
                    .saturating_sub(budget.fuel.saturating_add(budget.reserved)),
                budget.granted,
            ),
            tokens: state.used.used.total.unwrap_or(0),
        };
        let parent = state.parent;
        state.finished = parent.is_some();
        if parent.is_some() {
            self.close_box(agent, out);
        }
        // Its own children end first, so what they return reaches it
        // before it returns its own to its parent.
        if how == Ended::Interrupted {
            self.interrupt_children(agent, out);
            if agent == AgentId::MAIN {
                self.give_waiting_back(out);
            }
        }
        if let Some((parent_id, _)) = parent {
            self.give_back(agent, parent_id);
        }
        // The report waits for the journal's counts: the host journals the
        // releases above, then answers with `Event::Counted` (#527).
        if parent.is_some() {
            self.counting.insert(agent, counting);
            out.push(Command::Count { agent });
        }
    }

    /// The journal's counts for a child that ended: now its report is made
    /// and goes to its parent as the spawn call's result.
    pub(super) fn counted(&mut self, agent: AgentId, tally: Tally, out: &mut Vec<Command>) {
        let Some(waiting) = self.counting.remove(&agent) else {
            return;
        };
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let made = super::report::render(
            &super::report::Facts {
                name: &waiting.name,
                how: waiting.how,
                spent: waiting.spent,
                notes: &waiting.notes,
                message: &waiting.message,
                broke: waiting.broke.as_deref(),
                tally,
                requests: waiting.requests,
                tokens: waiting.tokens,
            },
            super::report::REPORT_LIMIT,
        );
        state.cut = made.rest;
        let report = (made.text, made.coverage);
        if let Some((parent, call)) = state.parent {
            let said = waiting.message;
            self.child_returned((parent, call), (agent, waiting.how), report, said, out);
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

pub(super) fn title(tool: &str) -> String {
    let mut letters = tool.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// The token of the wait a phase is in, if it waits on a site.
pub(super) fn awaited(phase: Phase) -> Option<Consult> {
    match phase {
        Phase::Opening(wait)
        | Phase::Judging(_, wait)
        | Phase::Settling(_, wait)
        | Phase::Stopping(wait) => Some(wait),
        Phase::Idle | Phase::Model | Phase::Asking(..) | Phase::Running(_) => None,
    }
}
