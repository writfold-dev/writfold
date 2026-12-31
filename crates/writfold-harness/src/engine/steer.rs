//! What the operator types while the main agent works (#872,
//! `spec/HarnessSteer.tla`). It waits, and goes with the next model request
//! once `prompt-submit` has passed it, after every result before it. A turn
//! that ends by itself starts the next one with what waits; after a stop, a
//! failure or a resume it goes back to the operator, and nothing runs until
//! they send it.
use super::{Engine, Slot};
use crate::{
    bus::{Envelope, Sender},
    event::{Attach, Command, Released, View},
    id::AgentId,
    site::{Injection, Site, Verdict},
};
use writfold_core::{guard::Decision, native::turn::Phase};

/// The most messages that wait: one more goes back to the operator.
pub const LIMIT: usize = 32;

/// What a message goes through before its recipient's request: the
/// operator's own words to the main agent are a prompt, anything else mail.
pub(super) fn site_of(envelope: &Envelope) -> Site {
    if envelope.from == Sender::Operator && envelope.to == AgentId::MAIN {
        Site::PromptSubmit
    } else {
        Site::MailDeliver
    }
}

/// A message that waits for a request, with what it brings.
#[derive(Debug)]
pub(crate) struct Waiting {
    pub text: String,
    pub blocks: Vec<crate::event::PasteBlock>,
    pub brings: Option<Box<Attach>>,
}

impl Engine {
    /// Whether the main agent can take a prompt now.
    pub(super) fn free(&self) -> bool {
        self.phase(AgentId::MAIN) == Some(Phase::Idle) && self.compacting.is_none()
    }

    /// Whether the operator's messages wait for a request.
    pub(crate) fn has_unsent(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Keep a message for the next request.
    pub(super) fn wait(&mut self, message: Waiting, out: &mut Vec<Command>) {
        if self.waiting.len() >= LIMIT {
            let Waiting { text, blocks, .. } = message;
            out.push(Command::Show(View::GivenBack { text, blocks }));
            return;
        }
        self.waiting.push_back(message);
        self.show_waiting(out);
        super::lifecycle::ops::notify_waiter_woken(self, AgentId::MAIN, out);
    }

    fn show_waiting(&self, out: &mut Vec<Command>) {
        let texts = self.waiting.iter().map(|one| one.text.clone()).collect();
        let blocks = self.waiting.iter().map(|one| one.blocks.clone()).collect();
        out.push(Command::Show(View::Waiting { texts, blocks }));
    }

    /// What waits, for the request being assembled.
    pub(super) fn take_waiting(&mut self) -> Vec<Envelope> {
        let seq = self.applied();
        (self.waiting.drain(..))
            .map(|message| Envelope {
                seq,
                from: Sender::Operator,
                id: None,
                to: AgentId::MAIN,
                text: message.text,
                brings: message.brings,
                blocks: message.blocks,
            })
            .collect()
    }

    /// Everything that waits goes back to the operator, as one text.
    pub(crate) fn give_waiting_back(&mut self, out: &mut Vec<Command>) {
        if self.waiting.is_empty() {
            return;
        }
        let items: Vec<(String, Vec<crate::event::PasteBlock>)> = self
            .waiting
            .drain(..)
            .map(|one| (one.text, one.blocks))
            .collect();
        self.show_waiting(out);
        let (text, blocks) = crate::event::join_prompts(&items);
        out.push(Command::Show(View::GivenBack { text, blocks }));
    }

    /// The turn is over and messages wait: the oldest starts the next one,
    /// and the others go with its first request.
    pub(super) fn start_waiting(&mut self, out: &mut Vec<Command>) {
        if !self.free() {
            return;
        }
        if let Some(message) = self.waiting.pop_front() {
            self.show_waiting(out);
            self.prompt(AgentId::MAIN, message, out);
        }
    }

    /// A held message `prompt-submit` passed: it is a prompt from here, in
    /// the transcript and for a rewind, with what the site put beside it.
    pub(super) fn steered(
        &mut self,
        (envelope, notes): (Envelope, Vec<Injection>),
        released: &mut Vec<Released>,
        out: &mut Vec<Command>,
    ) {
        let (agent, text, blocks) = (envelope.to, envelope.text, envelope.blocks);
        if let Some(state) = self.agents.get_mut(&agent) {
            state.prompts.push((text.clone(), true));
        }
        out.push(Command::Show(View::Prompt {
            agent,
            text: text.clone(),
            places: super::attach::places(&envelope.brings),
            blocks: blocks.clone(),
        }));
        released.push(Released::Prompt {
            text: text.clone(),
            blocks,
        });
        for row in notes {
            released.push(Released::Note {
                source: row.source.clone(),
                text: row.text.clone(),
            });
            out.push(Command::Show(View::Injected {
                agent,
                source: row.source,
                text: row.text,
            }));
        }
        self.brings_steered(agent, envelope.brings, released, out);
    }

    /// One that a rule refused: said as any refused prompt, and given back.
    pub(super) fn not_steered(&mut self, slot: Slot, reason: String, out: &mut Vec<Command>) {
        let verdict = slot.refused.unwrap_or_else(|| Verdict {
            decision: Decision::Deny.into(),
            reason,
            ..Verdict::expired(Site::PromptSubmit)
        });
        let (agent, text, blocks) = (slot.envelope.to, slot.envelope.text, slot.envelope.blocks);
        self.explain(
            agent,
            Site::PromptSubmit,
            super::turns::Refused::Other,
            verdict,
            out,
        );
        out.push(Command::Show(View::GivenBack { text, blocks }));
    }
}
