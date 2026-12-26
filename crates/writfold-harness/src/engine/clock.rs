//! The engine's clock: the last time it was given, and what that ends.
use super::{Engine, turns};
use crate::{
    event::{Command, View},
    id::AgentId,
};
use writfold_core::native::turn::Input;

impl Engine {
    pub fn now_ms(&self) -> u64 {
        self.now_ms
    }

    /// The first time at which a tick would end something, or `None` while
    /// nothing has a deadline. Before it a tick changes only the clock, so
    /// the driver need not give it one (#876).
    pub fn expires_at(&self) -> Option<u64> {
        let agents = (self.agents.values()).flat_map(|state| {
            (state.calls.iter().filter_map(|held| held.deadline)).chain(state.deadline)
        });
        (self.sends.values().map(|(_, _, at)| *at))
            .chain(self.sessions.values().map(|(_, at)| *at))
            .chain(self.asks.iter().filter_map(|open| open.deadline))
            .chain((self.compacting.as_ref()).and_then(|c| c.asked.map(|(_, _, at)| at)))
            .chain(agents)
            .min()
    }

    /// Time moves forward only. Every site past its deadline is undecided.
    pub(super) fn tick(&mut self, now_ms: u64, out: &mut Vec<Command>) {
        self.now_ms = self.now_ms.max(now_ms);
        self.expire_sends(out);
        self.expire_sessions(out);
        self.expire_asks(out);
        self.expire_compaction(out);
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
