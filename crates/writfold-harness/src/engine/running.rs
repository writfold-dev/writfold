//! Where a running call is (#532).
use super::Engine;
use crate::id::{AgentId, CallId};
use crate::turn::Phase;
use writfold_core::native::batch::Slot;

impl Engine {
    /// The position of `call` in `agent`'s batch, if it is running there.
    pub(crate) fn running_at(&self, agent: AgentId, call: CallId) -> Option<(AgentId, usize)> {
        let state = self.agents.get(&agent)?;
        let live = |at: usize| matches!(state.batch.slots.get(at), Some(Slot::Live(Phase::Running(c))) if *c == call);
        (0..state.batch.size)
            .find(|&at| live(at))
            .map(|at| (agent, at))
    }

    /// Whether the agent has this call running.
    pub(crate) fn is_running(&self, agent: AgentId, call: CallId) -> bool {
        self.phase(agent) == Some(Phase::Running(call))
            || self.agents.get(&agent).is_some_and(|state| {
                (0..state.batch.size).any(|at| {
                    matches!(state.batch.slots.get(at), Some(Slot::Live(Phase::Running(c))) if *c == call)
                })
            })
    }
}
