//! Goal state inside the engine (#1602, #1604): delegates every transition,
//! fuel grant, stop bound, claim count, and wake decision to Core's proved
//! [`writfold_core::native::goal`].
use super::{Engine, STOP_LIMIT};
use crate::id::AgentId;
use writfold_core::native::{
    budget,
    goal::{self, Event as GoalEvent, State as GoalState, Who},
};

/// Wrapper implementing `Default` (`GoalState::None`) for [`Engine`].
#[derive(Debug)]
pub(crate) struct GoalHeld(pub(crate) GoalState);

impl Default for GoalHeld {
    fn default() -> Self {
        GoalHeld(GoalState::None)
    }
}

impl Engine {
    /// Current proved goal state of the session.
    pub fn goal_state(&self) -> GoalState {
        self.goal.0
    }

    /// Apply one [`GoalEvent`] through Core's proved `native::goal::step` (#1602).
    pub(crate) fn apply_goal(&mut self, who: Who, ev: GoalEvent) {
        self.goal.0 = goal::step(self.goal.0, who, ev);
        if matches!(ev, GoalEvent::Set { .. } | GoalEvent::More(_)) {
            let fuel = goal::fuel(&self.goal.0, self.allowance());
            if let Some(main) = self.agents.get_mut(&AgentId::MAIN) {
                main.budget.fuel = fuel;
                main.spent = false;
                main.warned = false;
                self.ran_out = false;
            }
        }
    }

    /// Persist main agent's remaining fuel back into the open goal when a turn
    /// ends (`native::goal::Event::Settle`).
    pub(super) fn goal_settle(&mut self, agent: AgentId) {
        if agent != AgentId::MAIN {
            return;
        }
        let left = self
            .agents
            .get(&AgentId::MAIN)
            .map_or(0, |state| state.budget.fuel);
        self.goal.0 = goal::step(self.goal.0, Who::Host, GoalEvent::Settle(left));
    }

    /// Main agent's fuel for a woken turn without resetting operator-prompt
    /// claim counts (`native::goal::fuel`, #1604).
    pub(super) fn goal_wake_fuel(&self) -> u64 {
        goal::fuel(&self.goal.0, self.allowance())
    }

    /// Operator prompt/steer: step `GoalEvent::Prompt` (resetting claim count,
    /// clearing `Ended(_)` -> `None`) and return the main agent's fuel from
    /// `native::goal::fuel`.
    pub(super) fn goal_prompt_fuel(&mut self) -> u64 {
        self.goal.0 = goal::step(self.goal.0, Who::Operator, GoalEvent::Prompt);
        goal::fuel(&self.goal.0, self.allowance())
    }

    /// Effective stop bound for `agent` via `native::goal::stops`.
    pub(super) fn goal_stop_limit(&self, agent: AgentId) -> u8 {
        if agent != AgentId::MAIN {
            return STOP_LIMIT;
        }
        let bound = goal::stops(&self.goal.0, u64::from(STOP_LIMIT));
        u8::try_from(bound).unwrap_or(u8::MAX)
    }

    /// Step `GoalEvent::Claim` for main agent's claim call; returns `false`
    /// when a goal is open with zero claims left or already asking (#1602).
    pub(super) fn goal_claim(&mut self, agent: AgentId) -> bool {
        if agent != AgentId::MAIN {
            return false;
        }
        let GoalState::Open(before) = self.goal.0 else {
            return true;
        };
        if before.asking || before.claims == 0 {
            return false;
        }
        let next = goal::step(self.goal.0, Who::Model, GoalEvent::Claim);
        self.goal.0 = next;
        matches!(next, GoalState::Open(after) if after.asking)
    }

    /// Record the operator's yes/no on a claim box (`GoalEvent::Answer`).
    pub(super) fn goal_answer(&mut self, yes: bool) {
        self.goal.0 = goal::step(self.goal.0, Who::Operator, GoalEvent::Answer { yes });
    }

    /// Clear `asking` on resume (`GoalEvent::Resume`).
    pub(super) fn goal_resume(&mut self) {
        self.goal.0 = goal::step(self.goal.0, Who::Host, GoalEvent::Resume);
    }

    /// Total granted requests of the open goal, if any.
    pub(super) fn goal_granted(&self) -> Option<u64> {
        match self.goal.0 {
            GoalState::Open(g) => Some(g.granted),
            GoalState::None | GoalState::Ended(_) => None,
        }
    }

    /// Remaining model requests of the open goal (taking the live main turn's
    /// remaining fuel into account while a turn runs) (#1602).
    pub fn goal_left(&self) -> Option<u64> {
        match self.goal.0 {
            GoalState::Open(g) => {
                let live = self
                    .agents
                    .get(&AgentId::MAIN)
                    .map_or(g.left, |s| s.budget.fuel);
                Some(live.min(g.left))
            }
            GoalState::None | GoalState::Ended(_) => None,
        }
    }

    /// Restore an open goal (and its last synced `left`) after replaying a
    /// resumed session's journal (#1602).
    pub fn restore_goal(
        &mut self,
        check: Option<u64>,
        requests: u64,
        stops: u64,
        left: Option<u64>,
    ) {
        if !matches!(self.goal.0, GoalState::Open(_)) {
            self.goal.0 = goal::step(
                GoalState::None,
                Who::Operator,
                GoalEvent::Set {
                    check,
                    requests,
                    stops,
                },
            );
        }
        if let Some(n) = left {
            self.goal.0 = goal::step(self.goal.0, Who::Host, GoalEvent::Settle(n));
        }
        self.goal.0 = goal::step(self.goal.0, Who::Host, GoalEvent::Resume);
        let fuel = goal::fuel(&self.goal.0, self.allowance());
        if let Some(main) = self.agents.get_mut(&AgentId::MAIN) {
            main.budget = budget::root(fuel, main.budget.depth);
        }
    }

    /// Charge one request (e.g. a compaction summary request) against an open
    /// goal's allowance (#1602).
    pub(crate) fn goal_charge_one(&mut self) {
        if let GoalState::Open(g) = self.goal.0 {
            let next_left = g.left.saturating_sub(1);
            self.goal.0 = goal::step(self.goal.0, Who::Host, GoalEvent::Settle(next_left));
            if let Some(main) = self.agents.get_mut(&AgentId::MAIN) {
                main.budget = budget::root(next_left, main.budget.depth);
            }
        }
    }

    /// Whether the goal allows the host to start a turn (#1604).
    pub fn goal_may_start(&self) -> bool {
        goal::may_start(&self.goal.0)
    }

    /// Whether a background task wake may start a turn under the goal (#1604).
    pub fn goal_wake(&self, task_wakes: bool) -> bool {
        goal::wake(task_wakes, &self.goal.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Event;

    #[test]
    fn goal_fuel_stops_and_claims_follow_proved_kernel() {
        let mut engine = Engine::default();
        engine.step(Event::SessionStart);
        engine.step(Event::Goal {
            who: Who::Operator,
            event: GoalEvent::Set {
                check: None,
                requests: 12,
                stops: 5,
            },
        });
        assert_eq!(engine.goal_stop_limit(AgentId::MAIN), 5);
        assert_eq!(engine.goal_stop_limit(AgentId(1)), STOP_LIMIT);
        assert_eq!(engine.goal_granted(), Some(12));
        // Settle remaining fuel down to 4, then renew keeps 4 (does NOT reset to 300).
        engine.step(Event::Goal {
            who: Who::Host,
            event: GoalEvent::Settle(4),
        });
        assert_eq!(engine.goal_prompt_fuel(), 4);
        // `/goal more 10` adds 10 -> 14 left, 22 granted.
        engine.step(Event::Goal {
            who: Who::Operator,
            event: GoalEvent::More(10),
        });
        assert_eq!(engine.goal_granted(), Some(22));
        assert_eq!(engine.goal_prompt_fuel(), 14);
        // Claims are bounded by `stops` (5) until the next operator prompt.
        for _ in 0..5 {
            assert!(engine.goal_claim(AgentId::MAIN));
            assert!(!engine.goal_claim(AgentId::MAIN), "cannot double-ask");
            engine.goal_answer(false);
        }
        assert!(!engine.goal_claim(AgentId::MAIN), "exhausted claims");
        // Next operator prompt resets claims to `stops`.
        assert_eq!(engine.goal_prompt_fuel(), 14);
        assert!(engine.goal_claim(AgentId::MAIN));
        // Resume clears `asking`.
        engine.goal_resume();
        assert!(matches!(
            engine.goal_state(),
            GoalState::Open(g) if !g.asking
        ));
        // Zero requests blocks wake (`may_start` / `wake`).
        engine.step(Event::Goal {
            who: Who::Host,
            event: GoalEvent::Settle(0),
        });
        assert!(!engine.goal_may_start());
        assert!(!engine.goal_wake(true));
    }
}
