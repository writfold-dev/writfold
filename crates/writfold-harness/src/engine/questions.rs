//! The `ask` tool in the engine (#549). A call of kind `ask` is judged at
//! pre-tool like any other; dispatching it raises a request to the
//! operator on the same queue as a permission (#546). The operator is the
//! tool's worker: the call stays running while the box is open, and the
//! answer is its result, recorded at post-tool and released like any.
use super::{Engine, ask::Open};
use crate::{
    event::{Closure, Command, View},
    id::{Consult, RequestId},
    question::{Choice, Question},
    tool::{Call, Status},
};
use writfold_core::native::asked;

impl Engine {
    /// Dispatch an `ask` call: refuse a malformed one whole, answer at once
    /// when there is no operator, or raise the request.
    pub(crate) fn question(&mut self, call: &Call, out: &mut Vec<Command>) {
        let said = |text: &str| super::agents::report(Status::Ok, text.to_owned());
        let Some(question) = Question::parse(&call.subject, &call.args) else {
            let text = "ask: the call's arguments are not a question".to_owned();
            return self.returned(call.id, super::agents::report(Status::Error, text), out);
        };
        if let Some(flaw) = question.flaw() {
            let outcome = super::agents::report(Status::Error, format!("ask: {flaw}"));
            return self.returned(call.id, outcome, out);
        }
        if self.no_operator {
            return self.returned(call.id, said("unanswered: no operator"), out);
        }
        self.next_request = self.next_request.saturating_add(1);
        let request = RequestId(self.next_request);
        let at = asked::raise_at(self.asks.len()).min(self.asks.len());
        let deadline = (self.ask_wait_ms).map(|wait| self.now_ms.saturating_add(wait));
        self.asks.insert(
            at,
            Open {
                request,
                agent: call.agent,
                call: call.clone(),
                consult: Consult(0),
                deadline,
                question: Some(question.clone()),
            },
        );
        out.push(Command::Show(View::Asked {
            request,
            agent: call.agent,
            call: call.id,
            place: at,
            tool: call.tool.clone(),
            subject: call.subject.clone(),
            argv: None,
            question: Some(question),
        }));
    }

    /// The operator answered a question. Only the request in front is
    /// taken (`answer_needs_front`), and only a choice that was offered;
    /// anything else changes nothing.
    pub(crate) fn operator_chose(
        &mut self,
        request: RequestId,
        choice: &Choice,
        out: &mut Vec<Command>,
    ) {
        let front = self.asks.first();
        let offered = front
            .and_then(|open| open.question.as_ref())
            .is_some_and(|question| question.accepts(choice));
        if !offered || !asked::takes(front.map(|open| open.request.0), request.0) {
            return;
        }
        let open = self.asks.remove(0);
        out.push(Command::Show(View::Closed {
            request,
            how: Closure::Answered,
        }));
        let Some(question) = open.question else {
            return;
        };
        let text = question.result(choice, request.0);
        self.returned(open.call.id, super::agents::report(Status::Ok, text), out);
    }
}
