//! A picked path is a call (#1043, the paths RFC). The harness makes it
//! when the prompt is released, before the request: a step of one call, fed
//! to [`Engine::asked`] where a model's answer would arrive, so it is judged,
//! recorded and released by the code every call takes, with no decision of
//! its own here.
use super::{Engine, steer::Waiting};
use crate::{
    event::{Attach, Command, Released, View, Wanted},
    id::AgentId,
};
use writfold_core::native::batch;

impl Engine {
    /// What the prompt that follows brings: it is bound to that prompt when
    /// it arrives, by place and not by its words.
    pub(super) fn told_attach(&mut self, mut attach: Attach) {
        attach.reads.truncate(batch::MAX_CALLS);
        self.told = Some(Box::new(attach));
    }

    /// The operator sent `text`: it brings what was told for it.
    pub(super) fn prompted(&mut self, agent: AgentId, text: String, out: &mut Vec<Command>) {
        let brings = self.told.take().filter(|one| one.text == text);
        self.prompt(agent, Waiting { text, brings }, out);
    }

    /// A prompt was released to `agent`: its calls wait for the request.
    pub(super) fn brings(
        &mut self,
        agent: AgentId,
        attach: Option<Box<Attach>>,
        out: &mut Vec<Command>,
    ) {
        let (Some(attach), Some(state)) = (attach, self.agents.get_mut(&agent)) else {
            return;
        };
        for path in attach.unlooked {
            let text = format!("sent as text: {path} was not looked up before the prompt was sent");
            state.released.push(Released::Note {
                source: "attach".to_owned(),
                text: text.clone(),
            });
            out.push(Command::Show(View::Notice { agent, text }));
        }
        state.reads.extend(attach.reads);
    }

    /// The prompt that opened a turn was judged: what it brought waits for
    /// the request, or goes with a refused prompt.
    pub(super) fn opened_with(&mut self, agent: AgentId, passed: bool, out: &mut Vec<Command>) {
        let state = self.agents.get_mut(&agent);
        let brings = state.and_then(|state| state.prompt_brings.take());
        if passed {
            self.brings(agent, brings, out);
        }
    }

    /// The same for a message released at a request: what it says of names
    /// not looked up goes with that request.
    pub(super) fn brings_steered(
        &mut self,
        agent: AgentId,
        attach: Option<Box<Attach>>,
        released: &mut Vec<Released>,
        out: &mut Vec<Command>,
    ) {
        self.brings(agent, attach, out);
        if let Some(state) = self.agents.get_mut(&agent) {
            released.append(&mut state.released);
        }
    }

    /// The turn of `agent` ended: nothing it was still to read is read.
    pub(super) fn drop_brought(&mut self, agent: AgentId) {
        if let Some(state) = self.agents.get_mut(&agent) {
            state.reads.clear();
            state.reading = None;
            state.paid = false;
            state.prompt_brings = None;
        }
    }

    /// Before a request leaves, the next picked path is read. True when one
    /// was asked for: the request waits for it, and is not spent twice.
    pub(super) fn reads_first(
        &mut self,
        agent: AgentId,
        released: &mut Vec<Released>,
        out: &mut Vec<Command>,
    ) -> bool {
        let Some(state) = self.agents.get_mut(&agent) else {
            return false;
        };
        let Some(want) = state.reads.pop_front() else {
            return false;
        };
        // A folder's call is a listing, whose subject names it.
        let path = want.subject.strip_prefix("--paths ");
        state.reading = Some(path.unwrap_or(&want.subject).to_owned());
        state.paid = true;
        state.released = std::mem::take(released);
        self.asked(agent, vec![want], out);
        true
    }
}

/// What the model is given for the call the harness made for `path`.
pub(super) fn attached(path: String, released: Released) -> Released {
    match released {
        Released::Result { call, outcome } => Released::Attached {
            path,
            call,
            outcome,
        },
        Released::Refusal {
            call: _,
            reason,
            fix,
        } => Released::NotAttached { path, reason, fix },
        other @ (Released::Note { .. }
        | Released::Start { .. }
        | Released::Prompt { .. }
        | Released::Mail { .. }
        | Released::Attached { .. }
        | Released::NotAttached { .. }) => other,
    }
}

/// The calls a released prompt still owes.
pub(super) type Reads = std::collections::VecDeque<Wanted>;
