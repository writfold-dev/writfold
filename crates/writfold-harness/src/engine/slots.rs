//! Where each call of a step is in its batch: the site it waits on and the
//! token of its wait, read from the batch kernel's slots.
use super::{Engine, effect::gate};
use crate::{
    id::{AgentId, Consult},
    site::{Origin, Ruling, Site, Verdict},
    tool::Kind,
    turn::Phase,
};
use writfold_core::{guard::Decision, native::batch::Slot};

impl Engine {
    /// The site the call at `pos` waits on, by where the batch has it.
    pub(crate) fn call_site(&self, agent: AgentId, pos: usize) -> Option<Site> {
        let state = self.agents.get(&agent)?;
        let held = state.calls.get(pos)?;
        match state.batch.slots.get(pos)? {
            Slot::Live(Phase::Judging(..)) => Some(gate(held)),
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

    /// Dispatch either a single model call or a batch.
    pub(crate) fn asked_event(
        &mut self,
        event: crate::event::Event,
        out: &mut Vec<crate::event::Command>,
    ) {
        match event {
            crate::event::Event::ModelCall {
                agent,
                tool,
                kind,
                subject,
                args,
            } => self.asked(
                agent,
                vec![crate::event::Wanted::plain(tool, kind, subject, args)],
                out,
            ),
            crate::event::Event::ModelCalls { agent, calls } => self.asked(agent, calls, out),
            _ => {}
        }
    }

    /// A site that itself says `ask` at pre-tool says something is owed
    /// and was refused twice: the request is of kind `owed`, and the
    /// reason and next step are kept for the box.
    pub(super) fn note_owed(
        &mut self,
        agent: AgentId,
        pos: usize,
        phase: Phase,
        verdict: &Verdict,
    ) {
        if !matches!(phase, Phase::Judging(..)) || verdict.decision != Decision::Ask {
            return;
        }
        if let Some(held) = (self.agents.get_mut(&agent)).and_then(|s| s.calls.get_mut(pos)) {
            held.owed = Some((verdict.reason.clone(), verdict.fix.clone()));
            held.owed_step = verdict.decision == Ruling::Ask(Origin::Owed);
        }
    }
}
