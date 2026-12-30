//! A call is released to the model (#527): its result, or the refusal that
//! stood for it. Each release is also a line the host journals.
use super::report::{How, Release};
use super::{Command, Engine, Released, View};
use crate::id::{AgentId, CallId};

impl Engine {
    /// Show how the call at `pos` ended, as soon as it is answered: its
    /// release to the model may wait for an earlier call of the step
    /// (#1171). A result that a refusal stands for is not shown.
    pub(super) fn show_answered(&self, agent: AgentId, pos: usize, out: &mut Vec<Command>) {
        let held = (self.agents.get(&agent)).and_then(|state| state.calls.get(pos));
        if let Some(held) = held
            && held.refusal.is_none()
            && let Some(outcome) = &held.outcome
        {
            out.push(Command::Show(View::CallFinished {
                call: held.call.id,
                status: outcome.status,
                trailer: outcome.trailer(),
                did: outcome.did.clone(),
                pictures: outcome.pictures.clone(),
            }));
        }
    }

    /// Give the model the call's result, or the refusal that stood for it.
    pub(super) fn release(&mut self, agent: AgentId, call: CallId, out: &mut Vec<Command>) {
        let held = (self.agents.get(&agent))
            .and_then(|state| state.calls.iter().find(|held| held.call.id == call));
        let stop = match held {
            Some(held) if held.refusal.is_some() => {
                let kind = held.call.kind;
                self.stop_writing(agent, kind)
            }
            _ => None,
        };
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
                fix: stop.or(fix),
            };
            state.gives(refused);
        } else if let Some(outcome) = held.outcome.take() {
            state.wrote(kind);
            state.tally.result(kind, outcome.status);
            if !outcome.pictures.is_empty() {
                let add = u64::try_from(outcome.pictures.len())
                    .unwrap_or(u64::MAX)
                    .saturating_mul(super::compact::PICTURE_TOKENS);
                state.life.pending_picture_tokens =
                    state.life.pending_picture_tokens.saturating_add(add);
            }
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
            Some(path) => self.attached(path, released),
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
