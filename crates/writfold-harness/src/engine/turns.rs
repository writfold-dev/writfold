//! Carrying out what a turn's step answered, and feeding it verdicts.
use super::{Engine, awaited};
use crate::{
    event::{Command, Released, View},
    id::{AgentId, CallId, Consult},
    site::{Site, Verdict},
    tool::{Call, Kind, Outcome},
    turn::{Ended, Input, Output, Phase},
};
use writfold_core::guard::Decision;

/// What a refusal is about, for its explanation.
#[derive(Clone, Copy)]
enum Refused {
    /// A call refused before it ran.
    Call(CallId),
    /// The stop site: the turn continues with what is owed.
    Stop,
    Other,
}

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
            Phase::Opening(_) => Some(Site::PromptSubmit),
            Phase::Judging(..) => kind.map(gate),
            Phase::Settling(..) if kind == Some(Kind::Spawn) => Some(Site::SubagentReturn),
            Phase::Settling(..) => Some(Site::PostTool),
            Phase::Stopping(_) => Some(Site::Stop),
            Phase::Idle | Phase::Model | Phase::Running(_) => None,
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
        if self.mail_verdict(agent, site, consult, &verdict, out) {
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
            Phase::Judging(id, wait) if call == Some(id) => {
                (Input::Judged(wait, verdict.decision), Refused::Call(id))
            }
            Phase::Settling(id, _) if call == Some(id) && passed => {
                if let Some(outcome) = state.outcome.as_mut() {
                    outcome.receipt.record = verdict.record.clone();
                }
                (Input::Recorded(id), Refused::Other)
            }
            // A result that could not be recorded is withheld.
            Phase::Settling(id, wait) if call == Some(id) => (Input::Expired(wait), Refused::Other),
            Phase::Stopping(wait) => (Input::StopJudged(wait, verdict.decision), Refused::Stop),
            Phase::Idle
            | Phase::Model
            | Phase::Judging(..)
            | Phase::Running(_)
            | Phase::Settling(..) => return,
        };
        // The prompt reaches the model only once its site passed it.
        let asked = state.prompt.take();
        if let (true, Phase::Opening(_), Some(text)) = (passed, state.turn.phase, asked) {
            state.released.push(Released::Prompt { text });
        }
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
        if !passed {
            self.explain(agent, site, refused, verdict, out);
        }
        self.advance(agent, input, out);
    }

    /// Tell the model and the operator why, and what would meet it.
    fn explain(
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
        let head = match refused {
            Refused::Call(_) => {
                (state.pending.as_ref()).map(|call| (call.tool.clone(), call.subject.clone()))
            }
            _ => None,
        };
        let call = match refused {
            Refused::Call(id) => {
                state.released.push(Released::Refusal {
                    call: id,
                    reason: verdict.reason.clone(),
                    fix: verdict.fix.clone(),
                });
                Some(id)
            }
            Refused::Stop => {
                let fix = verdict.fix.as_deref().unwrap_or("nothing named");
                state.released.push(Released::Note {
                    source: site.name().to_owned(),
                    text: format!("{}; next: {fix}", verdict.reason),
                });
                None
            }
            Refused::Other => None,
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

    pub(crate) fn returned(&mut self, call: CallId, outcome: Outcome, out: &mut Vec<Command>) {
        let owner = self
            .agents
            .iter()
            .find(|(_, state)| state.turn.phase == Phase::Running(call))
            .map(|(id, _)| *id);
        let Some(agent) = owner else {
            // A late result (after an interrupt) is history, never released.
            let agent = self.owners.get(&call).copied().unwrap_or(AgentId::MAIN);
            out.push(Command::Show(View::Notice {
                agent,
                text: format!("a late result of call {} was kept and not released", call.0),
            }));
            return;
        };
        if let Some(state) = self.agents.get_mut(&agent) {
            state.outcome = Some(outcome);
        }
        let wait = self.fresh();
        self.advance(agent, Input::Returned(call, wait), out);
    }

    /// Carry out one answer of the turn's step.
    pub(crate) fn carry_out(&mut self, agent: AgentId, output: Output, out: &mut Vec<Command>) {
        match output {
            Output::Reject => {}
            Output::JudgePrompt(wait)
            | Output::Judge(_, wait)
            | Output::Record(_, wait)
            | Output::JudgeStop(wait) => {
                if let Some(site) = self.waiting_site(agent) {
                    self.consult(agent, site, wait, out);
                }
            }
            Output::AskOperator(call, _) => out.push(Command::Show(View::Notice {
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
        let released = std::mem::take(&mut state.released);
        if mail.is_empty() {
            out.push(Command::Request { agent, released });
        } else {
            // `mail-deliver` sees each message before the request leaves.
            self.hold_mail(agent, mail, released, out);
        }
    }

    fn ended(&mut self, agent: AgentId, how: Ended, out: &mut Vec<Command>) {
        out.push(Command::Show(View::TurnEnded { agent, how }));
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        state.pending = None;
        state.outcome = None;
        let said = std::mem::take(&mut state.last_text);
        let stopped = std::mem::take(&mut state.stopped);
        let report = match how {
            Ended::Interrupted => stopped_report(&stopped, &said),
            _ => said,
        };
        let parent = state.parent;
        state.finished = parent.is_some();
        if parent.is_some() {
            self.close_box(agent, out);
        }
        if how == Ended::Interrupted {
            self.interrupt_children(agent, out);
        }
        if let Some((parent, call)) = parent {
            self.child_returned(parent, call, how, report, out);
        }
    }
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
