//! What the main agent's turn is at.
use super::{BlockKind, Phase, Scene};
use writfold_harness::id::AgentId;

impl Scene {
    /// What the main agent's turn is at, for the line over the prompt.
    pub fn phase(&self) -> Phase {
        if self.starting {
            return Phase::Starting;
        }
        if !self.asks.is_empty() {
            return Phase::Asking;
        }
        if let Some(seconds) = self.resting.values().max() {
            return Phase::Resting(*seconds);
        }
        let mut open = (self.blocks.iter().rev())
            .take_while(|block| block.kind != BlockKind::Prompt)
            .filter(|block| block.agent == AgentId::MAIN && block.open);
        match open.next().map(|block| block.kind) {
            Some(BlockKind::Text) => Phase::Writing,
            Some(BlockKind::Call) => Phase::Running,
            _ => Phase::Thinking,
        }
    }

    pub(super) fn rest(&mut self, agent: AgentId, seconds: u64) {
        match seconds {
            0 => self.resting.remove(&agent),
            _ => self.resting.insert(agent, seconds),
        };
    }
}
