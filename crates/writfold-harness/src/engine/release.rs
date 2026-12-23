//! A call is released to the model (#527): its result, or the refusal that
//! stood for it. Each release is also a line the host journals.
use super::report::{How, Release};
use super::{Command, Engine, Released, View};
use crate::id::{AgentId, CallId};

impl Engine {
    /// Give the model the call's result, or the refusal that stood for it.
    pub(super) fn release(&mut self, agent: AgentId, call: CallId, out: &mut Vec<Command>) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let id = call;
        let Some(held) = state.calls.iter_mut().find(|held| held.call.id == id) else {
            return;
        };
        let kind = held.call.kind;
        if let Some((reason, fix)) = held.refusal.take() {
            state.tally.refuse();
            out.push(Command::Release(Release {
                agent,
                call: id,
                kind,
                how: How::Refused,
            }));
            state.said();
            let refused = Released::Refusal {
                call: id,
                reason,
                fix,
            };
            state.gives(refused);
        } else if let Some(outcome) = held.outcome.take() {
            out.push(Command::Show(View::CallFinished {
                call: id,
                status: outcome.status,
                trailer: outcome.trailer(),
                did: outcome.did.clone(),
            }));
            state.tally.result(kind, outcome.status);
            out.push(Command::Release(Release {
                agent,
                call: id,
                kind,
                how: How::Result(outcome.status),
            }));
            state.said();
            state.gives(Released::Result { call: id, outcome });
        }
    }
}

impl super::Agent {
    /// The next request carries `released`; for a call the harness made,
    /// under the path it read.
    fn gives(&mut self, released: Released) {
        let released = match self.reading.take() {
            Some(path) => super::attach::attached(path, released),
            None => released,
        };
        self.released.push(released);
    }

    /// A result goes to the model: what was said before it is kept apart.
    fn said(&mut self) {
        if !self.tail.is_empty() {
            self.said_before = std::mem::take(&mut self.tail);
        }
    }
}
