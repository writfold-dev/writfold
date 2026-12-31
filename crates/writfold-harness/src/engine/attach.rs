//! A picked path is a call (#1043, the paths RFC). The harness makes it
//! when the prompt is released, before the request: a step of one call, fed
//! to [`Engine::asked`] where a model's answer would arrive, so it is judged,
//! recorded and released by the code every call takes, with no decision of
//! its own here.
use super::{Engine, steer::Waiting};
use crate::{
    event::{Attach, Command, PROMPT_BYTES, Released, View, Wanted, within},
    id::AgentId,
    tool::Status,
};
/// At most eight picked paths attach to one prompt (#1043).
const MAX_ATTACH: usize = 8;

/// Why a path is not read once its prompt's bytes are used.
const USED: &str = "the 256 KiB of this prompt are used";

/// Where the prompt of `brings` names its paths.
pub(super) fn places(brings: &Option<Box<Attach>>) -> Vec<(usize, usize)> {
    (brings.as_ref()).map_or_else(Vec::new, |attach| attach.places.clone())
}

impl Engine {
    /// What the prompt that follows brings: it is bound to that prompt when
    /// it arrives, by place and not by its words.
    pub(super) fn told_attach(&mut self, mut attach: Attach) {
        attach.reads.truncate(MAX_ATTACH);
        self.told = Some(Box::new(attach));
    }

    /// The operator sent `text`: it brings what was told for it.
    pub(super) fn prompted(
        &mut self,
        agent: AgentId,
        text: String,
        blocks: Vec<crate::event::PasteBlock>,
        out: &mut Vec<Command>,
    ) {
        let brings = self.told.take().filter(|one| one.text == text);
        self.prompt(
            agent,
            Waiting {
                text,
                blocks,
                brings,
            },
            out,
        );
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
        let reads = attach.reads.into_iter().enumerate();
        state.reads.extend(reads.map(|(at, want)| (at == 0, want)));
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
            state.cut_tried = false;
            state.prompt_brings = None;
        }
        self.compact_turn_ended(agent);
    }

    /// Before a request leaves, the next picked path is read. True when one
    /// was asked for: the request waits for it, and is not spent twice. A
    /// path after the bytes of its prompt are used is not read, and the
    /// request says so.
    pub(super) fn reads_first(
        &mut self,
        agent: AgentId,
        released: &mut Vec<Released>,
        out: &mut Vec<Command>,
    ) -> bool {
        let Some(state) = self.agents.get_mut(&agent) else {
            return false;
        };
        while let Some((first, mut want)) = state.reads.pop_front() {
            if first {
                state.left = PROMPT_BYTES;
            }
            // A folder's call is a listing, whose subject names it.
            let path = want.subject.strip_prefix("--paths ");
            let path = path.unwrap_or(&want.subject).to_owned();
            if state.left == 0 {
                let text = format!("not attached: {path}: {USED}");
                out.push(Command::Show(View::Notice { agent, text }));
                released.push(Released::NotAttached {
                    call: None,
                    reason: USED.to_owned(),
                    fix: (want.tool == "read").then(|| format!("read {path}")),
                    path,
                });
                continue;
            }
            if want.tool == "read" {
                want.args = within(state.left);
            }
            state.reading = Some(path);
            state.paid = true;
            state.released = std::mem::take(released);
            self.asked(agent, vec![want], out);
            return true;
        }
        false
    }
}

impl super::Agent {
    /// What the model is given for the call the harness made for `path`,
    /// counted against the bytes of its prompt.
    pub(super) fn attached(&mut self, path: String, released: Released) -> Released {
        match released {
            Released::Result { call, outcome } if outcome.status == Status::Ok => {
                // Counted by what is sent: for what is not text, the line
                // that says so. Pictures are counted by their weight, not
                // against the 256 KiB text limit (#1593).
                if outcome.pictures.is_empty() {
                    self.left = self.left.saturating_sub(outcome.text.len());
                }
                Released::Attached {
                    path,
                    call,
                    outcome,
                }
            }
            // A call that failed says why in its own words.
            Released::Result { call, outcome } => {
                let raw = outcome.text.trim_end();
                let (reason, fix) = match raw.split_once("; next: ") {
                    Some((why, next)) => (why.to_owned(), Some(next.to_owned())),
                    None => (raw.to_owned(), None),
                };
                Released::NotAttached {
                    call: Some(call),
                    path,
                    reason,
                    fix,
                }
            }
            Released::Refusal { call, reason, fix } => Released::NotAttached {
                call: Some(call),
                path,
                reason: format!("refused: {reason}"),
                fix,
            },
            other @ (Released::Note { .. }
            | Released::Interrupted { .. }
            | Released::Start { .. }
            | Released::Prompt { .. }
            | Released::Mail { .. }
            | Released::Attached { .. }
            | Released::NotAttached { .. }) => other,
        }
    }
}

/// The calls a released prompt still owes, each with whether it is the
/// first of its prompt.
pub(super) type Reads = std::collections::VecDeque<(bool, Wanted)>;
