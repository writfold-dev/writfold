//! The requests to the operator the scene knows of (#551): raised and
//! closed by the engine's views, in the engine's queue order, the first
//! the one shown.
use super::{BlockKind, Scene, block};
use writfold_harness::{event::ModelChoice, event::View, id::AgentId, id::RequestId};

/// One request waiting for the operator.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AskRow {
    pub request: RequestId,
    pub agent: AgentId,
    pub tool: String,
    /// The exact bytes of what would run.
    pub subject: String,
    /// The command's words when it is one plain argv.
    pub argv: Option<Vec<String>>,
    /// The question, when the request is an `ask` call's (#549).
    pub question: Option<writfold_harness::question::Question>,
    /// The rung, reason, folders and digest (#547).
    pub detail: writfold_harness::detail::Detail,
}

impl Scene {
    /// The operator chose the model.
    pub(super) fn chose(&mut self, choice: &ModelChoice) {
        let effort = choice.effort.as_deref();
        let effort = effort.map_or_else(String::new, |word| format!(" · effort {word}"));
        let text = format!("model {}{effort} · from the next request", choice.id);
        let text = crate::decide::escape(&text);
        self.push(block(AgentId::MAIN, BlockKind::Notice, text, false));
        self.model = Some(choice.clone());
    }

    /// A request was raised, or closed.
    pub(super) fn ask_view(&mut self, view: &View) {
        match view {
            View::Asked {
                request,
                agent,
                place,
                tool,
                subject,
                argv,
                question,
                detail,
                ..
            } => {
                if question.is_none() {
                    self.asked.insert(request.0, detail.rung.clone());
                }
                let row = AskRow {
                    request: *request,
                    agent: *agent,
                    tool: tool.clone(),
                    subject: subject.clone(),
                    argv: argv.clone(),
                    question: question.clone(),
                    detail: (**detail).clone(),
                };
                let at = (*place).min(self.asks.len());
                self.asks.insert(at, row);
            }
            View::Closed { request, .. } => self.asks.retain(|row| row.request != *request),
            View::MailQueued { .. }
            | View::Waiting { .. }
            | View::GivenBack { .. }
            | View::MailDelivered { .. }
            | View::MailBounced { .. }
            | View::MailRefused { .. }
            | View::AgentAdded { .. }
            | View::AgentModel { .. }
            | View::AgentStatus { .. }
            | View::Prompt { .. }
            | View::Text { .. }
            | View::Delta { .. }
            | View::CallStarted { .. }
            | View::CallOutput { .. }
            | View::CallFinished { .. }
            | View::Refused { .. }
            | View::Notice { .. }
            | View::Usage { .. }
            | View::Limits { .. }
            | View::RequestFailed { .. }
            | View::Loaded { .. }
            | View::Branch(_)
            | View::Tree(_)
            | View::Model(_)
            | View::Uncertain(_)
            | View::Injected { .. }
            | View::TurnEnded { .. }
            | View::Owes { .. }
            | View::Mode { .. }
            | View::Approvals { .. }
            | View::Rewound { .. }
            | View::Compacted { .. } => {}
        }
    }

    /// The request shown: the queue's first.
    pub fn front(&self) -> Option<&AskRow> {
        self.asks.first()
    }

    /// What an agent is doing, for the status line: the head of its last
    /// call, and while its request waits for the operator, that.
    pub fn doing(&self, agent: AgentId) -> String {
        if self.starting {
            return "starting".to_owned();
        }
        match self.waiting_place(agent) {
            Some(place) => crate::rows::waiting(place),
            None => (self.agents.iter())
                .find(|row| row.agent == agent)
                .map_or_else(|| "starting".to_owned(), |row| row.status.clone()),
        }
    }

    /// Where an agent's request stands: 0 is shown, 1 is second in line.
    pub fn waiting_place(&self, agent: AgentId) -> Option<usize> {
        self.asks.iter().position(|row| row.agent == agent)
    }

    /// The name an agent's rows carry.
    pub fn name(&self, agent: AgentId) -> String {
        self.name_of(agent)
    }
}

impl Scene {
    /// The mode Shift+Tab switches to (#550): the other one.
    pub fn mode_to_switch_to(&self) -> writfold_harness::event::Mode {
        use writfold_harness::event::Mode;
        if self.confirm {
            Mode::Auto
        } else {
            Mode::Confirm
        }
    }
}
