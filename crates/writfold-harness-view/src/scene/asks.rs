//! The requests to the operator the scene knows of (#551): raised and
//! closed by the engine's views, in the engine's queue order, the first
//! the one shown.
use super::{BlockKind, Scene, block};
use std::collections::BTreeMap;
use writfold_harness::{
    event::{Answer, ModelChoice, View},
    id::{AgentId, CallId, RequestId},
};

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

/// The calls asked about, and what was answered for those with no block
/// yet: a call starts only after its answer.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Answers {
    asked: BTreeMap<RequestId, CallId>,
    given: BTreeMap<CallId, String>,
}

impl Answers {
    pub(super) fn take(&mut self, call: CallId) -> Option<String> {
        self.given.remove(&call)
    }
}

/// `yes, once`, `no · "use the other branch"`, as the operator's row.
fn said(answer: Answer, words: Option<&str>) -> String {
    let said = match answer {
        Answer::Once => "yes, once",
        Answer::Session => "yes, for this session",
        Answer::Refuse => "no",
    };
    match words.map(str::trim).filter(|words| !words.is_empty()) {
        Some(words) => crate::decide::escape(&format!("you: {said} · \"{words}\"")),
        None => format!("you: {said}"),
    }
}

impl Scene {
    /// The answer goes on the call's block, now or when it has one.
    fn answered(&mut self, request: RequestId, answer: Option<&(Answer, Option<String>)>) {
        let call = self.answers.asked.remove(&request);
        let (Some(call), Some((answer, words))) = (call, answer) else {
            return;
        };
        let row = said(*answer, words.as_deref());
        match self.call(call) {
            Some(block) => {
                block.answer = Some(row);
                block.rev = block.rev.wrapping_add(1);
            }
            None => {
                self.answers.given.insert(call, row);
            }
        }
    }

    /// The operator chose the model or its effort: one row, what changed
    /// first and the effort always named. A first choice whose model the
    /// scene does not know reads as a change of model.
    pub(super) fn chose(&mut self, choice: &ModelChoice) {
        let before = (self.main_model()).map_or(self.opened_with.as_str(), |model| &model.id);
        let ModelChoice { id, effort } = choice;
        let effort = effort.as_deref().unwrap_or("default");
        let text = match before == *id {
            true => format!("effort {effort} · {id} · from the next request"),
            false => format!("model {id} · effort {effort} · from the next request"),
        };
        let text = crate::decide::escape(&text);
        self.push(block(AgentId::MAIN, BlockKind::Chosen, text, false));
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
                call,
            } => {
                if question.is_none() {
                    self.answers.asked.insert(*request, *call);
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
            View::Closed {
                request, answer, ..
            } => {
                self.asks.retain(|row| row.request != *request);
                self.answered(*request, answer.as_ref());
            }
            View::Approvals { held } => self.approvals.clone_from(held),
            View::Work { folders } => self.work.clone_from(folders),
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
