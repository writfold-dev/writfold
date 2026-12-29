//! Carrying out what a turn's step answered, and feeding it verdicts.
use super::Engine;
use super::report::Counting;
use super::report::Tally;
use super::steer::Waiting;
use crate::{
    event::{Command, Released, View},
    id::{AgentId, CallId, Consult},
    site::{Site, Verdict},
    turn::{Ended, Input, Output, Phase},
};
use writfold_core::{guard::Decision, native::budget};

/// What a refusal is about, for its explanation.
#[derive(Clone, Copy)]
pub(super) enum Refused {
    /// A call refused before it ran, at this position of its step.
    Call(CallId, usize),
    /// The stop site: the turn continues with what is owed.
    Stop,
    Other,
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
        self.keep_owed_on_prompt(agent, out);
        if let Some(state) = self.agents.get_mut(&agent) {
            state.prompts.push((text.clone(), false));
            state.prompt = Some(text);
            state.prompt_brings = message.brings;
        }
        self.renew(agent);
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
        if self.verdict_call(agent, site, consult, call, &verdict, out)
            || self.late_report(agent, site, consult, call, &verdict, out)
        {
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
            Phase::Opening(wait) => (
                Input::Prompted(wait, verdict.decision.word()),
                Refused::Other,
            ),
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
        Self::inject_into(agent, &mut state.released, verdict, out);
    }

    pub(super) fn inject_into(
        agent: AgentId,
        released: &mut Vec<Released>,
        verdict: &Verdict,
        out: &mut Vec<Command>,
    ) {
        for row in &verdict.injected {
            released.push(Released::Note {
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
        if !steered.is_empty() {
            // The operator's word starts the allowance again, as a prompt does.
            self.renew(agent);
        }
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        // A request that waited behind a picked file was spent already.
        let (left, may) = match std::mem::take(&mut state.paid) {
            true => (state.budget, true),
            false => budget::spend(state.budget),
        };
        state.budget = left;
        if !may {
            state.spent = true;
            // The main agent's end says it itself (`note_ran_out`).
            if agent != AgentId::MAIN {
                out.push(Command::Show(View::Notice {
                    agent,
                    text: "out of model requests: the turn ends".to_owned(),
                }));
            }
            self.interrupt(agent, out);
            return;
        }
        self.tell_mode(agent, out);
        self.warn_low(agent, left, out);
        let mut mail = self.mail.take(agent);
        mail.extend(steered);
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let mut released = std::mem::take(&mut state.released);
        super::resumed::say(state, &mut released);
        if mail.is_empty() {
            self.send_request(agent, released, out);
        } else {
            // `mail-deliver` sees each message before the request leaves.
            self.hold_mail(agent, mail, released, out);
        }
    }

    pub(super) fn ended(&mut self, agent: AgentId, how: Ended, out: &mut Vec<Command>) {
        let how = self.settle_owed_end(agent, how, out);
        self.note_ran_out(agent, how, out);
        out.push(Command::Show(View::TurnEnded { agent, how }));
        self.drop_brought(agent);
        self.keep_owed(agent, how);
        self.end_owned(agent, out);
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

    /// Whatever ended the turn, what it owned ends with it (#1850): a
    /// request held for its mail, and the children still working, at any
    /// depth. Its own end first, so what they return reaches it before it
    /// returns its own to its parent.
    fn end_owned(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        self.drop_hold(agent, out);
        self.interrupt_children(agent, out);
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
        let mut notes: Vec<String> = (stopped.iter())
            .map(|(call, unsure)| super::report::stopped_note(call, *unsure))
            .collect();
        notes.extend(state.sealed.clone().filter(|note| !note.is_empty()));
        // A child whose stop was still refused when its bound ran out says
        // what it still owed (#725): the parent reads it in the report.
        if how == Ended::Unsettled
            && let Some(owed) = state.owed.take()
        {
            notes.push(format!("it ended with its stop still owing: {owed}"));
        }
        notes.extend(self.passed_owed_notes(agent));
        let place = self.placed(agent);
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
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
            place,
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
        if how == Ended::Interrupted && agent == AgentId::MAIN {
            self.give_waiting_back(out);
        }
        if let Some((parent_id, _)) = parent {
            self.propagate_passed_owed(agent, parent_id, out);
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
                place: &waiting.place,
                tally,
                requests: waiting.requests,
                tokens: waiting.tokens,
            },
            super::report::REPORT_LIMIT,
        );
        state.cut = made.rest;
        out.push(Command::Show(View::Ran(agent, waiting.place.clone())));
        let report = (made.text, made.coverage);
        // A spent budget or a failed request ends a turn as a stop does.
        let stopped = !waiting.spent && waiting.broke.is_none();
        if let Some((parent, call)) = state.parent {
            let said = waiting.message;
            self.child_returned(
                (parent, call),
                (agent, waiting.how, stopped),
                report,
                said,
                out,
            );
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
