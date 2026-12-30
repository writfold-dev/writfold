//! The engine's clock: the last time it was given, and what that ends.
use super::{Engine, turns};
use crate::{
    event::{Command, View},
    id::{AgentId, Consult},
};
use writfold_core::native::turn::Input;

enum Timer {
    Send(Consult),
    Session(Consult),
    Compaction,
    Call(AgentId, usize),
    Agent(AgentId),
}

impl Timer {
    fn deadline(self, engine: &mut Engine) -> Option<&mut u64> {
        match self {
            Self::Send(id) => Some(&mut engine.sends.get_mut(&id)?.deadline_ms),
            Self::Session(id) => Some(&mut engine.sessions.get_mut(&id)?.1),
            Self::Compaction => Some(&mut engine.compacting.as_mut()?.asked.as_mut()?.2),
            Self::Call(id, pos) => engine
                .agents
                .get_mut(&id)?
                .calls
                .get_mut(pos)?
                .deadline
                .as_mut(),
            Self::Agent(id) => engine.agents.get_mut(&id)?.deadline.as_mut(),
        }
    }
}

impl Engine {
    /// A fresh token for one wait on a site, never given before in this
    /// session.
    pub(crate) fn fresh(&mut self) -> Consult {
        self.next_consult = self.next_consult.saturating_add(1);
        Consult(self.next_consult)
    }

    pub fn now_ms(&self) -> u64 {
        self.now_ms
    }

    /// The first time at which a tick would end something, or `None` while
    /// nothing has a deadline. Before it a tick changes only the clock, so
    /// the driver need not give it one (#876).
    pub fn expires_at(&self) -> Option<u64> {
        self.expires_beside(&[])
    }

    /// A held consultation does not wake the edge. An operator box, even
    /// one for another position of the same batch, always can.
    pub(crate) fn expires_beside(&self, unasked: &[Consult]) -> Option<u64> {
        let mut next = self.asks.iter().filter_map(|open| open.deadline).min();
        if let Some(at) = super::lifecycle::ops::next_wait_deadline(self) {
            next = Some(next.map_or(at, |old| old.min(at)));
        }
        self.sites(unasked, |_, at, held| {
            if !held {
                next = Some(next.map_or(at, |old| old.min(at)));
            }
        });
        next
    }

    /// Give only sites still waiting to be asked back the elapsed time.
    /// Use the same clock list for the wake and the tick, including mail's
    /// one shared deadline for all the slots of a delivery.
    pub(super) fn delay_sites(&mut self, now_ms: u64, unasked: &[Consult]) {
        let elapsed = now_ms.saturating_sub(self.now_ms);
        let mut changes = Vec::new();
        self.sites(unasked, |timer, at, held| {
            if held {
                changes.push((timer, at.saturating_add(elapsed)));
            }
        });
        for (timer, at) in changes {
            if let Some(deadline) = timer.deadline(self) {
                *deadline = at;
            }
        }
    }

    fn sites(&self, unasked: &[Consult], mut visit: impl FnMut(Timer, u64, bool)) {
        let held = |id: Consult| unasked.contains(&id);
        for (&id, send) in &self.sends {
            visit(Timer::Send(id), send.deadline_ms, held(id));
        }
        for (&id, (_, at)) in &self.sessions {
            visit(Timer::Session(id), *at, held(id));
        }
        if let Some((_, id, at)) = self.compacting.as_ref().and_then(|c| c.asked) {
            visit(Timer::Compaction, at, held(id));
        }
        for (&agent, state) in &self.agents {
            for (pos, call) in state.calls.iter().enumerate() {
                if let Some(at) = call.deadline {
                    visit(
                        Timer::Call(agent, pos),
                        at,
                        self.wait_at(agent, pos).is_some_and(held),
                    );
                }
            }
            if let Some(at) = state.deadline {
                let paused = match &state.hold {
                    Some(mail) => mail.slots.iter().any(|slot| held(slot.consult)),
                    None => turns::awaited(state.turn.phase).is_some_and(held),
                };
                visit(Timer::Agent(agent), at, paused);
            }
        }
    }

    /// Time moves forward only. Every site past its deadline is undecided.
    pub(super) fn tick(&mut self, now_ms: u64, out: &mut Vec<Command>) {
        self.now_ms = self.now_ms.max(now_ms);
        self.expire_sends(out);
        self.expire_sessions(out);
        self.expire_asks(out);
        self.expire_compaction(out);
        super::lifecycle::ops::expire_waits(self, out);
        let late: Vec<AgentId> = self
            .agents
            .iter()
            .filter(|(_, state)| {
                state.deadline.is_some_and(|at| at <= self.now_ms)
                    || state
                        .calls
                        .iter()
                        .any(|held| held.deadline.is_some_and(|at| at <= self.now_ms))
            })
            .map(|(id, _)| *id)
            .collect();
        for agent in late {
            self.expire_calls(agent, out);
            let due = self.agents.get(&agent).and_then(|s| s.deadline);
            if due.is_none_or(|at| at > self.now_ms) {
                continue;
            }
            if self.expire_hold(agent, out) {
                continue;
            }
            let Some(state) = self.agents.get(&agent) else {
                continue;
            };
            let Some(wait) = turns::awaited(state.turn.phase) else {
                continue;
            };
            if let Some(site) = self.waiting_site(agent) {
                out.push(Command::Show(View::Refused {
                    agent,
                    call: None,
                    site,
                    reason: crate::site::Verdict::expired(site).reason,
                    fix: None,
                    head: None,
                    parts: None,
                }));
            }
            self.advance(agent, Input::Expired(wait), out);
        }
    }
}
