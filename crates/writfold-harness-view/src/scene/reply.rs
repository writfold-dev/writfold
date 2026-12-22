//! The reply being written: words from the wire, then the engine's own text.
use super::{BlockKind, Scene, block};
use writfold_harness::id::AgentId;

impl Scene {
    /// Words from the wire: painted now, replaced by the engine's text.
    pub(super) fn delta(&mut self, agent: AgentId, text: &str) {
        let open = self
            .blocks
            .iter_mut()
            .rev()
            .find(|block| block.agent == agent && block.kind == BlockKind::Text && block.open);
        match open {
            Some(block) if block.live => {
                block.body.push_str(text);
                block.rev = block.rev.wrapping_add(1);
            }
            _ => {
                let mut fresh = block(agent, BlockKind::Text, String::new(), true);
                fresh.body = text.to_owned();
                fresh.live = true;
                self.push(fresh);
            }
        }
        self.status(agent, "writing".to_owned(), true);
    }

    pub(super) fn text(&mut self, agent: AgentId, text: &str) {
        let streaming = self
            .blocks
            .iter_mut()
            .rev()
            .find(|block| block.agent == agent && block.kind == BlockKind::Text && block.open);
        match streaming {
            Some(block) if block.live => {
                // What was painted from the wire gives way to the reply.
                block.body = text.to_owned();
                block.live = false;
                block.rev = block.rev.wrapping_add(1);
            }
            Some(block) => {
                block.body.push_str(text);
                block.rev = block.rev.wrapping_add(1);
            }
            None => {
                let mut fresh = block(agent, BlockKind::Text, String::new(), true);
                fresh.body = text.to_owned();
                self.push(fresh);
            }
        }
        self.status(agent, "writing".to_owned(), true);
    }
}
