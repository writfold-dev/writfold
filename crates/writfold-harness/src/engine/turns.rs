//! Carrying out what a turn's step answered, and feeding it verdicts.
mod end;
use super::Engine;
use super::report::Tally;
use super::steer::Waiting;
use crate::{
    event::{Command, Released, View},
    id::{AgentId, CallId, Consult},
    site::{Site, Verdict},
    turn::{Input, Output, Phase},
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
        if agent == AgentId::MAIN {
            self.tasks_on_operator_prompt();
        }
        let (text, blocks) = (message.text, message.blocks);
        out.push(Command::Show(View::Prompt {
            agent,
            text: text.clone(),
            places: super::attach::places(&message.brings),
            blocks: blocks.clone(),
        }));
        self.keep_owed_on_prompt(agent, out);
        let due_tasks = self.take_due_task_notes(agent);
        if let Some(state) = self.agents.get_mut(&agent) {
            state.life.stop_nudge_count = 0;
            state.prompts.push((text.clone(), false));
            state.prompt = Some((text, blocks));
            state.prompt_brings = message.brings;
            for note in due_tasks {
                state.released.push(Released::Note {
                    source: "task".to_owned(),
                    text: note,
                });
            }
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
        if passed && let Some((text, blocks)) = &asked {
            state.released.push(Released::Prompt {
                text: text.clone(),
                blocks: blocks.clone(),
            });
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
            out.push(Command::Show(View::Waiting {
                texts: Vec::new(),
                blocks: Vec::new(),
            }));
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
        let due_tasks = self.take_due_task_notes(agent);
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let mut released = std::mem::take(&mut state.released);
        for note in due_tasks {
            released.push(Released::Note {
                source: "task".to_owned(),
                text: note,
            });
        }
        super::resumed::say(state, &mut released);
        if mail.is_empty() {
            self.send_request(agent, released, out);
        } else {
            // `mail-deliver` sees each message before the request leaves.
            self.hold_mail(agent, mail, released, out);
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
        let said = waiting.message;
        let how = waiting.how;
        let spent = waiting.spent;
        let broke = waiting.broke.is_some();
        super::lifecycle::wake::record_child_result(
            self, agent, how, spent, broke, said, report.0, report.1, out,
        );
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
