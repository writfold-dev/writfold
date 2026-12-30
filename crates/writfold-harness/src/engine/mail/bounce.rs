//! Dropping held mail on interrupt and returning bounced mail to its sender.
use super::super::{
    Engine,
    steer::{Waiting, site_of},
};
use crate::{
    bus::{Envelope, Sender},
    event::{Command, Released, View},
    id::AgentId,
    site::Site,
};

impl Engine {
    /// An interrupt drops a held request: its mail bounces.
    pub(crate) fn drop_hold(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        let Some(hold) = self
            .agents
            .get_mut(&agent)
            .and_then(|state| state.hold.take())
        else {
            return;
        };
        // What the request held besides mail goes with the next one: the
        // results among it answer calls the model is waiting on.
        if let Some(state) = self.agents.get_mut(&agent) {
            state.released.splice(0..0, hold.released);
        }
        for (at, slot) in hold.slots.into_iter().enumerate() {
            // The operator's own words wait again, before any newer ones:
            // the stop then gives all of them back.
            if site_of(&slot.envelope) == Site::PromptSubmit {
                let at = at.min(self.waiting.len());
                let message = Waiting {
                    text: slot.envelope.text,
                    brings: slot.envelope.brings,
                };
                self.waiting.insert(at, message);
                continue;
            }
            self.bounce(slot.envelope, "the turn was interrupted", out);
        }
    }

    /// Return one message to its sender.
    pub(super) fn bounce(&mut self, envelope: Envelope, reason: &str, out: &mut Vec<Command>) {
        let Envelope { from, to, text, .. } = envelope;
        let address = (self.agents.get(&to))
            .map_or_else(|| format!("agent {}", to.0), |state| state.address.clone());
        out.push(Command::Show(View::MailBounced {
            from,
            to,
            text: text.clone(),
            reason: reason.to_owned(),
        }));
        let sender = match from {
            Sender::Agent(sender) => self.agents.get_mut(&sender).filter(|state| !state.finished),
            Sender::Operator => None,
        };
        if let Some(state) = sender {
            state.released.push(Released::Note {
                source: "mail".to_owned(),
                text: format!("mail to {address} was returned: {reason}: {text}"),
            });
        }
    }
}
