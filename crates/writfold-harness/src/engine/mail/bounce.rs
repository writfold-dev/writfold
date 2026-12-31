//! Dropping held mail on interrupt and returning bounced mail to its sender.
use super::super::{
    Engine,
    steer::{Waiting, site_of},
};
use crate::{
    bus::{Envelope, MailFate, Refused, Sender},
    event::{Command, Released, View},
    id::{AgentId, Consult},
    site::{Site, Verdict},
    turn::Ended,
};
use writfold_core::native::mail::{self, Route};

/// Mail to a child that ended says where to read what it did, by path (#1064, #1838).
fn ended_address(engine: &Engine, address: &str) -> String {
    let found = (engine.at_address(address).into_iter())
        .filter(|(_, state)| state.finished)
        .map(|(_, state)| state.address.as_str())
        .next();
    match found {
        Some(path) => {
            format!("{address} has ended; nothing was queued. What it did: read agent:{path}")
        }
        None => format!("{address} has ended; nothing was queued"),
    }
}

/// Queue one message with an optional program message ID.
pub(crate) fn queue_with(
    engine: &mut Engine,
    from: Sender,
    id: Option<String>,
    address: &str,
    text: String,
) -> Result<(), String> {
    let (route, to) = engine.route_to(from, address);
    let to = match (route, to) {
        (Route::Queue, Some(to)) => to,
        (Route::Ambiguous, _) => return Err(format!("{address} names more than one agent")),
        (Route::Ended, _) => return Err(ended_address(engine, address)),
        (Route::Queue | Route::Unknown, _) => return Err(format!("no agent at {address}")),
    };
    let envelope = Envelope {
        brings: None,
        blocks: Vec::new(),
        seq: engine.applied(),
        from,
        id,
        to,
        text: text.clone(),
    };
    let owner = engine.agents.get(&to).and_then(|s| s.life.spawner);
    engine
        .mail
        .post_quota(envelope, owner)
        .map_err(|why| match why {
            Refused::Full => {
                "the recipient reads at its next request; put it in your report, or wait".to_owned()
            }
            Refused::Unknown => format!("no agent at {address}"),
        })?;
    engine.shown.push(View::MailQueued { from, to, text });
    Ok(())
}

/// External mail (operator or calling program) awaiting its `mail-send` verdict.
#[derive(Clone, Debug)]
pub(crate) struct PendingSend {
    pub from: Sender,
    pub id: Option<String>,
    pub to: AgentId,
    pub text: String,
    pub deadline_ms: u64,
}

pub(crate) fn emit_fate(
    id: Option<String>,
    fate: MailFate,
    reason: Option<String>,
    out: &mut Vec<Command>,
) {
    if let Some(id) = id {
        out.push(Command::MailFate { id, fate, reason });
    }
}

pub(crate) fn continue_from_operator(
    engine: &mut Engine,
    (from, id, to, address, text): (Sender, Option<String>, AgentId, &str, String),
    out: &mut Vec<Command>,
) {
    if let Err(reason) =
        super::super::lifecycle::cont::operator_continue_resting(engine, to, text.clone(), out)
    {
        out.push(Command::Show(View::MailRefused {
            from,
            to: address.to_owned(),
            text,
            reason: reason.clone(),
        }));
        emit_fate(id, MailFate::Refused, Some(reason), out);
    }
}

pub(crate) fn sent_idle_program(
    engine: &mut Engine,
    (from, id, to, text): (Sender, Option<String>, AgentId, String),
    verdict: &Verdict,
    out: &mut Vec<Command>,
) {
    if engine.tasks.outside_wakes && verdict.decision == writfold_core::guard::Decision::Pass {
        if super::super::lifecycle::wake::try_wake_outside_mail(engine, text.clone(), true, out) {
            emit_fate(id, MailFate::Delivered, None, out);
        } else {
            let reason = "wake bound reached; waiting for next prompt".to_owned();
            out.push(Command::Show(View::MailBounced {
                from,
                to,
                text,
                reason: reason.clone(),
            }));
            emit_fate(id, MailFate::Bounced, Some(reason), out);
        }
        return;
    }
    let reason = "the turn ended first".to_owned();
    out.push(Command::Show(View::MailBounced {
        from,
        to,
        text,
        reason: reason.clone(),
    }));
    emit_fate(id, MailFate::Bounced, Some(reason), out);
}

pub(crate) fn refuse_program_delivery(
    engine: &Engine,
    agent: AgentId,
    id: Option<String>,
    text: String,
    reason: String,
    out: &mut Vec<Command>,
) {
    let address = engine
        .agents
        .get(&agent)
        .map_or_else(|| format!("agent {}", agent.0), |s| s.address.clone());
    out.push(Command::Show(View::MailRefused {
        from: Sender::Program,
        to: address,
        text,
        reason: reason.clone(),
    }));
    emit_fate(id, MailFate::Refused, Some(reason), out);
}

/// Bounce any program-sent mail left waiting for `main` or awaiting `mail-send`
/// when `main`'s turn ends (`native::mail::close_box`, #1082).
pub(crate) fn bounce_program_on_end(
    engine: &mut Engine,
    agent: AgentId,
    how: Ended,
    out: &mut Vec<Command>,
) {
    if agent != AgentId::MAIN {
        return;
    }
    let reason = if how == Ended::Interrupted {
        "the turn was interrupted"
    } else {
        "the turn ended first"
    };
    let pending: Vec<Consult> = engine
        .sends
        .iter()
        .filter(|(_, send)| send.from == Sender::Program && send.to == agent)
        .map(|(c, _)| *c)
        .collect();
    for consult in pending {
        if let Some(send) = engine.sends.remove(&consult) {
            out.push(Command::Show(View::MailBounced {
                from: send.from,
                to: send.to,
                text: send.text,
                reason: reason.to_owned(),
            }));
            emit_fate(send.id, MailFate::Bounced, Some(reason.to_owned()), out);
        }
    }
    let waiting = engine.mail.take_program(agent);
    let wait_ids: Vec<u32> = (0..waiting.len())
        .map(|n| u32::try_from(n).unwrap_or(u32::MAX))
        .collect();
    let mut all: Vec<Option<Envelope>> = waiting.into_iter().map(Some).collect();
    for idx in mail::close_box(&[], &wait_ids) {
        if let Some(envelope) = all.get_mut(idx as usize).and_then(Option::take) {
            engine.bounce(envelope, reason, out);
        }
    }
}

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
                    blocks: slot.envelope.blocks,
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
        let Envelope {
            from, id, to, text, ..
        } = envelope;
        let address = (self.agents.get(&to))
            .map_or_else(|| format!("agent {}", to.0), |state| state.address.clone());
        out.push(Command::Show(View::MailBounced {
            from,
            to,
            text: text.clone(),
            reason: reason.to_owned(),
        }));
        if let Some(id) = id {
            out.push(Command::MailFate {
                id,
                fate: crate::bus::MailFate::Bounced,
                reason: Some(reason.to_owned()),
            });
        }
        let sender = match from {
            Sender::Agent(sender) => self.agents.get_mut(&sender).filter(|state| !state.finished),
            Sender::Operator | Sender::Program => None,
        };
        if let Some(state) = sender {
            state.released.push(Released::Note {
                source: "mail".to_owned(),
                text: format!("mail to {address} was returned: {reason}: {text}"),
            });
        }
    }

    /// A hold whose deadline passed: what has not been answered is refused.
    pub(crate) fn expire_hold(&mut self, agent: AgentId, out: &mut Vec<Command>) -> bool {
        let Some(hold) = self
            .agents
            .get_mut(&agent)
            .and_then(|state| state.hold.as_mut())
        else {
            return false;
        };
        for slot in &mut hold.slots {
            slot.answer
                .get_or_insert_with(|| Err(Verdict::expired(site_of(&slot.envelope)).reason));
        }
        self.finish_hold(agent, out);
        true
    }

    /// A child's turn ended for good: mail held for delivery and mail still
    /// waiting for it are all returned to their senders, in order, and none is
    /// kept (`native::mail::close_box`, #1844, #1835).
    pub(crate) fn close_box(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        let held: Vec<Envelope> = self
            .agents
            .get_mut(&agent)
            .and_then(|state| state.hold.take())
            .map(|h| h.slots.into_iter().map(|s| s.envelope).collect())
            .unwrap_or_default();
        let waiting = self.mail.close(agent);
        let held_n = held.len();
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let held_ids: Vec<u32> = (0..held_n).map(count).collect();
        let wait_ids: Vec<u32> = (held_n..held_n.saturating_add(waiting.len()))
            .map(count)
            .collect();
        let mut all: Vec<Option<Envelope>> = held.into_iter().chain(waiting).map(Some).collect();
        for idx in mail::close_box(&held_ids, &wait_ids) {
            if let Some(envelope) = all.get_mut(idx as usize).and_then(Option::take) {
                self.bounce(envelope, "its recipient's turn ended before delivery", out);
            }
        }
    }

    /// An operator send whose deadline passed was not judged: refused.
    pub(crate) fn expire_sends(&mut self, out: &mut Vec<Command>) {
        let now = self.now_ms();
        let late: Vec<Consult> = (self.sends.iter())
            .filter(|(_, send)| send.deadline_ms <= now)
            .map(|(id, _)| *id)
            .collect();
        for consult in late {
            if let Some(send) = self.sends.remove(&consult) {
                self.sent(send, &Verdict::expired(Site::MailSend), out);
            }
        }
    }
}
