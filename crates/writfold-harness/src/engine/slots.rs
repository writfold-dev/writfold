//! Where each call of a step is in its batch: the site it waits on and the
//! token of its wait, read from the batch kernel's slots.
use super::{Engine, effect::gate};
use crate::{
    id::{AgentId, Consult},
    site::Site,
    tool::Kind,
    turn::Phase,
};
use writfold_core::native::batch::Slot;

impl Engine {
    /// The site the call at `pos` waits on, by where the batch has it.
    pub(crate) fn call_site(&self, agent: AgentId, pos: usize) -> Option<Site> {
        let state = self.agents.get(&agent)?;
        let held = state.calls.get(pos)?;
        match state.batch.slots.get(pos)? {
            Slot::Live(Phase::Judging(..)) => Some(gate(&held.call)),
            Slot::Live(Phase::Settling(..)) if held.call.kind == Kind::Spawn => {
                Some(Site::SubagentReturn)
            }
            Slot::Live(Phase::Settling(..)) => Some(Site::PostTool),
            Slot::Open
            | Slot::Answered(_)
            | Slot::Live(
                Phase::Idle
                | Phase::Opening(_)
                | Phase::Model
                | Phase::Asking(..)
                | Phase::Running(_)
                | Phase::Stopping(_),
            ) => None,
        }
    }

    /// The token of the wait the call at `pos` is in.
    pub(super) fn wait_at(&self, agent: AgentId, pos: usize) -> Option<Consult> {
        let state = self.agents.get(&agent)?;
        match state.batch.slots.get(pos)? {
            Slot::Live(Phase::Judging(_, wait) | Phase::Settling(_, wait)) => Some(*wait),
            Slot::Open
            | Slot::Answered(_)
            | Slot::Live(
                Phase::Idle
                | Phase::Opening(_)
                | Phase::Model
                | Phase::Asking(..)
                | Phase::Running(_)
                | Phase::Stopping(_),
            ) => None,
        }
    }
}
