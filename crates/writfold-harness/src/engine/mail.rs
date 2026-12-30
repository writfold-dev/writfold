//! Mail in the engine (#528): addresses the host assigns, routing by
//! address through the proved kernel, the operator's word, delivery at the
//! next request after `mail-deliver` has seen each message, and what
//! becomes of mail when its recipient ends. Mail is data and carries no
//! authority. The routing decision and the end-of-turn bounce are
//! `native::mail` (proved); everything here is bookkeeping around them.
use super::{Engine, Hold, Slot, steer::site_of};
use crate::{
    bus::{Envelope, MailFate, Sender},
    event::{Command, Released, View},
    id::{AgentId, Consult},
    site::{Site, Verdict},
    tool::Status,
    turn::Phase,
};
use writfold_core::{
    guard::Decision,
    native::{
        mail::{self, Route},
        names,
    },
};

pub(super) mod addresses;
mod bounce;
pub(crate) use bounce::{
    PendingSend, bounce_program_on_end, emit_fate, queue_with, refuse_program_delivery,
};

fn count(items: usize) -> u32 {
    u32::try_from(items).unwrap_or(u32::MAX)
}

/// Whether `from` may write to `target` under the tree relation (#1838).
fn may_mail_target(engine: &Engine, from: Sender, target: AgentId) -> bool {
    let (is_operator, sender_id, sender_parent) = match from {
        Sender::Operator | Sender::Program => (true, 0, None),
        Sender::Agent(id) => (false, id.0, addresses::parent_of(engine, id).map(|p| p.0)),
    };
    let target_parent = addresses::parent_of(engine, target).map(|p| p.0);
    names::can_write(
        is_operator,
        sender_id,
        sender_parent,
        target.0,
        target_parent,
    )
}

impl Engine {
    /// Who an address names (visible to `from` under the tree relation), and
    /// what the mail routing kernel answers about it. Paths outside the tree
    /// relation are filtered out so they answer identically to unknown (#1838).
    pub(super) fn route_to(&self, from: Sender, address: &str) -> (Route, Option<AgentId>) {
        let held = |ended: bool| {
            (self.at_address(address).into_iter())
                .filter(|(id, _)| may_mail_target(self, from, *id))
                .filter(|(_, state)| state.finished == ended)
                .map(|(id, _)| id)
                .collect::<Vec<_>>()
        };
        let (live, gone) = (held(false), held(true));
        let route = mail::route(count(live.len()), count(gone.len()));
        (route, live.first().copied())
    }

    /// Queue one message, or say why not. The tree relation and routing kernel
    /// decide; a full box is the bus's refusal, never a drop.
    pub(crate) fn queue(
        &mut self,
        from: Sender,
        address: &str,
        text: String,
    ) -> Result<(), String> {
        queue_with(self, from, None, address, text)
    }

    /// Mail to a child that ended says where to read what it did, by path (#1064, #1838).
    pub(super) fn ended_address(&self, address: &str) -> String {
        let found = (self.at_address(address).into_iter())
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

    /// An agent's `mail` call: the subject is the address.
    pub(crate) fn post(&mut self, call: &crate::tool::Call, out: &mut Vec<Command>) {
        let from = Sender::Agent(call.agent);
        let result = self.queue(from, &call.subject, call.args.clone());
        out.extend(self.shown.drain(..).map(Command::Show));
        let outcome = match result {
            Ok(()) => super::agents::report(Status::Ok, format!("queued for {}", call.subject)),
            Err(why) => {
                out.push(Command::Show(View::MailRefused {
                    from,
                    to: call.subject.clone(),
                    text: call.args.clone(),
                    reason: why.clone(),
                }));
                super::agents::report(Status::Error, format!("not queued: {why}"))
            }
        };
        self.returned(call.id, outcome, out);
    }

    /// External mail (operator or calling program): judged at mail-send first,
    /// under a wait of its own, then queued like any other.
    pub(crate) fn operator_mail(
        &mut self,
        from: Sender,
        id: Option<String>,
        to: AgentId,
        text: String,
        out: &mut Vec<Command>,
    ) {
        let live = self.agents.get(&to).is_some_and(|state| !state.finished);
        if !live {
            let reason = "that agent has ended; nothing was queued".to_owned();
            let label = addresses::address_of(self, to)
                .map_or_else(|| format!("agent {}", to.0), str::to_owned);
            out.push(Command::Show(View::MailRefused {
                from,
                to: label,
                text,
                reason: reason.clone(),
            }));
            emit_fate(id, MailFate::Refused, Some(reason), out);
            return;
        }
        if from == Sender::Program && to == AgentId::MAIN && self.phase(to) == Some(Phase::Idle) {
            let reason = "the turn ended first".to_owned();
            out.push(Command::Show(View::MailBounced {
                from,
                to,
                text,
                reason: reason.clone(),
            }));
            emit_fate(id, MailFate::Bounced, Some(reason), out);
            return;
        }
        let consult = self.fresh();
        let deadline_ms = self.now_ms().saturating_add(Site::MailSend.deadline_ms());
        self.sends.insert(
            consult,
            PendingSend {
                from,
                id,
                to,
                text,
                deadline_ms,
            },
        );
        out.push(Command::Consult {
            agent: to,
            site: Site::MailSend,
            consult,
            call: None,
            outcome: None,
            said: None,
            deadline_ms,
        });
    }

    /// Whether this verdict is for mail, and if so, take it.
    pub(crate) fn mail_verdict(
        &mut self,
        agent: AgentId,
        site: Site,
        consult: Consult,
        verdict: &Verdict,
        out: &mut Vec<Command>,
    ) -> bool {
        match site {
            Site::MailSend if self.sends.contains_key(&consult) => {
                if let Some(send) = self.sends.remove(&consult) {
                    self.sent(send, verdict, out);
                }
                true
            }
            Site::MailDeliver => {
                self.delivered(agent, consult, verdict, out);
                true
            }
            Site::PromptSubmit if self.held(agent, consult) => {
                self.delivered(agent, consult, verdict, out);
                true
            }
            Site::PromptSubmit
            | Site::MailSend
            | Site::SessionStart
            | Site::ModelRequest
            | Site::SkillLoad
            | Site::PlanChange
            | Site::PreTool
            | Site::PostTool
            | Site::SubagentStart
            | Site::SubagentReturn
            | Site::PreCompact
            | Site::PostCompact
            | Site::Stop
            | Site::Deliver
            | Site::Publish
            | Site::SessionEnd => false,
        }
    }

    /// Whether a held request waits for this answer.
    fn held(&self, agent: AgentId, consult: Consult) -> bool {
        (self
            .agents
            .get(&agent)
            .and_then(|state| state.hold.as_ref()))
        .is_some_and(|hold| hold.slots.iter().any(|slot| slot.consult == consult))
    }

    fn sent(&mut self, send: PendingSend, verdict: &Verdict, out: &mut Vec<Command>) {
        let PendingSend {
            from, id, to, text, ..
        } = send;
        let Some(address) = self
            .agents
            .get(&to)
            .map(|state| self.sitting_address(state).to_owned())
        else {
            emit_fate(id, MailFate::Refused, Some("unknown recipient".into()), out);
            return;
        };
        if from == Sender::Program && to == AgentId::MAIN && self.phase(to) == Some(Phase::Idle) {
            let reason = "the turn ended first".to_owned();
            out.push(Command::Show(View::MailBounced {
                from,
                to,
                text,
                reason: reason.clone(),
            }));
            emit_fate(id, MailFate::Bounced, Some(reason), out);
            return;
        }
        let result = if verdict.decision == Decision::Pass {
            queue_with(self, from, id.clone(), &address, text.clone())
        } else {
            Err(verdict.reason.clone())
        };
        out.extend(self.shown.drain(..).map(Command::Show));
        if let Err(reason) = result {
            out.push(Command::Show(View::MailRefused {
                from,
                to: address,
                text,
                reason: reason.clone(),
            }));
            emit_fate(id, MailFate::Refused, Some(reason), out);
        }
    }

    /// The request is assembled for `agent` with mail waiting: ask
    /// `mail-deliver` about each message, then send the request.
    pub(crate) fn hold_mail(
        &mut self,
        agent: AgentId,
        mail: Vec<Envelope>,
        released: Vec<Released>,
        out: &mut Vec<Command>,
    ) {
        let held_len = self
            .agents
            .get(&agent)
            .and_then(|s| s.hold.as_ref())
            .map_or(0, |h| h.slots.len());
        if !mail::can_take(held_len) {
            return;
        }
        let deadline_ms = self
            .now_ms()
            .saturating_add(Site::MailDeliver.deadline_ms());
        let mut slots = Vec::new();
        for envelope in mail {
            let consult = self.fresh();
            let site = site_of(&envelope);
            out.push(Command::Consult {
                agent,
                site,
                consult,
                call: None,
                outcome: None,
                said: (site == Site::PromptSubmit).then(|| envelope.text.clone()),
                deadline_ms,
            });
            slots.push(Slot {
                consult,
                envelope,
                answer: None,
                notes: Vec::new(),
                refused: None,
            });
        }
        if let Some(state) = self.agents.get_mut(&agent) {
            state.deadline = Some(deadline_ms);
            state.hold = Some(Hold { released, slots });
        }
    }

    fn delivered(
        &mut self,
        agent: AgentId,
        consult: Consult,
        verdict: &Verdict,
        out: &mut Vec<Command>,
    ) {
        let Some(hold) = self
            .agents
            .get_mut(&agent)
            .and_then(|state| state.hold.as_mut())
        else {
            return;
        };
        let Some(slot) = hold.slots.iter_mut().find(|slot| slot.consult == consult) else {
            return;
        };
        if slot.answer.is_none() {
            if site_of(&slot.envelope) == Site::PromptSubmit {
                slot.notes = verdict.injected.clone();
                slot.refused = (verdict.decision != Decision::Pass).then(|| verdict.clone());
            }
            slot.answer = Some(
                (verdict.decision == Decision::Pass)
                    .then_some(())
                    .ok_or_else(|| verdict.reason.clone()),
            );
        }
        if hold.slots.iter().all(|slot| slot.answer.is_some()) {
            self.finish_hold(agent, out);
        }
    }

    /// Send the held request: the mail that passed goes in it, in order;
    /// the rest bounces to its senders (`native::mail::partition_held`).
    fn finish_hold(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        let Some(hold) = self
            .agents
            .get_mut(&agent)
            .and_then(|state| state.hold.take())
        else {
            return;
        };
        let mut released = hold.released;
        let ids: Vec<u32> = (0..hold.slots.len()).map(count).collect();
        let passes: Vec<bool> = hold
            .slots
            .iter()
            .map(|s| matches!(s.answer, Some(Ok(()))))
            .collect();
        let (delivered_ids, _) = mail::partition_held(&ids, &passes);
        for (idx, slot) in hold.slots.into_iter().enumerate() {
            let passed = delivered_ids.contains(&count(idx));
            if site_of(&slot.envelope) == Site::PromptSubmit {
                match (passed, &slot.answer) {
                    (true, Some(Ok(()))) => {
                        let words = (slot.envelope, slot.notes);
                        self.steered(words, &mut released, out);
                    }
                    (_, Some(Err(why))) => {
                        let why = why.clone();
                        self.not_steered(slot, why, out);
                    }
                    _ => self.not_steered(slot, "prompt-submit did not answer".into(), out),
                }
                continue;
            }
            let Envelope { from, id, text, .. } = slot.envelope.clone();
            match (passed, slot.answer) {
                (true, Some(Ok(()))) => {
                    let from_address = match from {
                        Sender::Operator => "operator".to_owned(),
                        Sender::Program => "program".to_owned(),
                        Sender::Agent(sender) => addresses::address_of(self, sender)
                            .unwrap_or("unknown")
                            .to_owned(),
                    };
                    out.push(Command::Show(View::MailDelivered {
                        from,
                        to: agent,
                        text: text.clone(),
                    }));
                    emit_fate(id, MailFate::Delivered, None, out);
                    released.push(Released::Mail {
                        from,
                        from_address,
                        text,
                    });
                }
                (_, Some(Err(reason))) if from == Sender::Program => {
                    refuse_program_delivery(self, agent, id, text, reason, out);
                }
                (_, Some(Err(reason))) => self.bounce(slot.envelope, &reason, out),
                _ if from == Sender::Program => {
                    let reason = "mail-deliver did not answer".to_owned();
                    refuse_program_delivery(self, agent, id, text, reason, out);
                }
                _ => self.bounce(slot.envelope, "mail-deliver did not answer", out),
            }
        }
        if let Some(state) = self.agents.get_mut(&agent) {
            state.deadline = None;
        }
        self.send_request(agent, released, out);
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
}
