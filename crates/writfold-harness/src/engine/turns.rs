//! Carrying out what a turn's step answered, and feeding it verdicts.
use super::Engine;
use crate::{
    event::{Command, Released, View},
    id::{AgentId, CallId},
    site::{Site, Verdict},
    tool::{Kind, Outcome},
    turn::{Ended, Input, Output, Phase},
};
use writfold_core::guard::Decision;

/// The site that judges a call before it runs.
fn gate(kind: Kind) -> Site {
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
        let kind = state.pending.as_ref().map(|call| call.kind);
        match state.turn.phase {
            Phase::Opening => Some(Site::PromptSubmit),
            Phase::Judging(_) => kind.map(gate),
            Phase::Settling(_) if kind == Some(Kind::Spawn) => Some(Site::SubagentReturn),
            Phase::Settling(_) => Some(Site::PostTool),
            Phase::Stopping => Some(Site::Stop),
            Phase::Idle | Phase::Model | Phase::Running(_) => None,
        }
    }

    pub(crate) fn prompt(&mut self, agent: AgentId, text: String, out: &mut Vec<Command>) {
        if self.phase(agent) != Some(Phase::Idle) {
            return;
        }
        out.push(Command::Show(View::Prompt { agent, text }));
        self.advance(agent, Input::Prompt, out);
    }

    /// A site answered. An answer from a site the turn is not waiting on,
    /// or about another call, changes nothing.
    pub(crate) fn verdict(
        &mut self,
        agent: AgentId,
        site: Site,
        call: Option<CallId>,
        verdict: Verdict,
        out: &mut Vec<Command>,
    ) {
        if self.waiting_site(agent) != Some(site) {
            return;
        }
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let passed = verdict.decision == Decision::Pass;
        let input = match state.turn.phase {
            Phase::Opening => Input::Prompted(verdict.decision),
            Phase::Judging(id) if call == Some(id) => Input::Judged(id, verdict.decision),
            Phase::Settling(id) if call == Some(id) && passed => {
                if let Some(outcome) = state.outcome.as_mut() {
                    outcome.receipt.record = verdict.record.clone();
                }
                Input::Recorded(id)
            }
            // A result that could not be recorded is withheld.
            Phase::Settling(id) if call == Some(id) => Input::Expired,
            Phase::Stopping => Input::StopJudged(verdict.decision),
            Phase::Idle
            | Phase::Model
            | Phase::Judging(_)
            | Phase::Running(_)
            | Phase::Settling(_) => return,
        };
        for row in &verdict.injected {
            state.released.push(Released::Note {
                source: row.source.clone(),
                text: row.text.clone(),
            });
        }
        if !passed {
            self.explain(agent, site, input, verdict, out);
        }
        self.advance(agent, input, out);
    }

    /// Tell the model and the operator why, and what would meet it.
    fn explain(
        &mut self,
        agent: AgentId,
        site: Site,
        input: Input,
        verdict: Verdict,
        out: &mut Vec<Command>,
    ) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let call = match input {
            Input::Judged(id, _) => {
                state.released.push(Released::Refusal {
                    call: id,
                    reason: verdict.reason.clone(),
                    fix: verdict.fix.clone(),
                });
                Some(id)
            }
            Input::StopJudged(_) => {
                let fix = verdict.fix.as_deref().unwrap_or("nothing named");
                state.released.push(Released::Note {
                    source: site.name().to_owned(),
                    text: format!("{}; next: {fix}", verdict.reason),
                });
                None
            }
            Input::Prompt
            | Input::Prompted(_)
            | Input::Wants(_)
            | Input::Returned(_)
            | Input::Recorded(_)
            | Input::Done
            | Input::Expired
            | Input::Interrupt => None,
        };
        out.push(Command::Show(View::Refused {
            agent,
            call,
            site,
            reason: verdict.reason,
            fix: verdict.fix,
        }));
    }

    pub(crate) fn returned(&mut self, call: CallId, outcome: Outcome, out: &mut Vec<Command>) {
        let owner = self
            .agents
            .iter()
            .find(|(_, state)| state.turn.phase == Phase::Running(call))
            .map(|(id, _)| *id);
        let Some(agent) = owner else {
            // A late result (after an interrupt) is history, never released.
            out.push(Command::Show(View::Notice {
                agent: AgentId::MAIN,
                text: format!("a late result of call {} was kept and not released", call.0),
            }));
            return;
        };
        if let Some(state) = self.agents.get_mut(&agent) {
            state.outcome = Some(outcome);
        }
        self.advance(agent, Input::Returned(call), out);
    }

    /// Carry out one answer of the turn's step.
    pub(crate) fn carry_out(&mut self, agent: AgentId, output: Output, out: &mut Vec<Command>) {
        match output {
            Output::Reject => {}
            Output::JudgePrompt | Output::Judge(_) | Output::Record(_) | Output::JudgeStop => {
                if let Some(site) = self.waiting_site(agent) {
                    self.consult(agent, site, out);
                }
            }
            Output::AskOperator(call) => out.push(Command::Show(View::Notice {
                agent,
                text: format!("call {} waits for the operator's answer", call.0),
            })),
            Output::Dispatch(_) => self.dispatch(agent, out),
            Output::Release(_) => self.release(agent, out),
            Output::Request | Output::Refuse(_) | Output::Continue => self.request(agent, out),
            Output::End(how) => self.ended(agent, how, out),
        }
    }

    fn release(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        if let (Some(call), Some(outcome)) = (state.pending.take(), state.outcome.take()) {
            out.push(Command::Show(View::CallFinished {
                call: call.id,
                status: outcome.status,
                trailer: outcome.trailer(),
            }));
            state.released.push(Released::Result {
                call: call.id,
                outcome,
            });
        }
        self.request(agent, out);
    }

    /// Send the agent's next model request with everything released to it.
    pub(crate) fn request(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        let mail = self.mail.take(agent);
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        state.pending = None;
        let mut released = std::mem::take(&mut state.released);
        released.extend(mail.into_iter().map(|envelope| Released::Mail {
            from: envelope.from,
            text: envelope.text,
        }));
        out.push(Command::Request { agent, released });
    }

    fn ended(&mut self, agent: AgentId, how: Ended, out: &mut Vec<Command>) {
        out.push(Command::Show(View::TurnEnded { agent, how }));
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        state.pending = None;
        state.outcome = None;
        let report = std::mem::take(&mut state.last_text);
        if let Some((parent, call)) = state.parent {
            self.child_returned(parent, call, how, report, out);
        }
    }
}
