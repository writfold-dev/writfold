//! What the agents have spent, and what the operator asked to be told
//! (#850).
use super::{Block, BlockKind, Fact, Scene, block};
use writfold_harness::{event::Spent, id::AgentId};

impl Scene {
    pub(super) fn usage(&mut self, agent: AgentId, spent: Spent, context: Option<u64>) {
        if let Some(row) = self.agents.iter_mut().find(|row| row.agent == agent) {
            row.tokens = spent.used.total;
            row.spent = spent;
            row.context = context;
        }
    }

    pub(super) fn compacted(
        &mut self,
        agent: AgentId,
        (dropped, kept): (usize, usize),
        rows: usize,
    ) {
        let text = format!(
            "context cut: {dropped} items dropped, {kept} kept, {rows} required rows put back"
        );
        self.push(block(agent, BlockKind::Notice, text, false));
        if let Some(row) = self.agents.iter_mut().find(|row| row.agent == agent) {
            row.context = None;
        }
    }

    /// The tokens an agent's context holds, as far as its model has said.
    pub fn context(&self, agent: AgentId) -> Option<u64> {
        (self.agents.iter()).find(|row| row.agent == agent)?.context
    }

    pub(super) fn request_failed(&mut self, agent: AgentId, request: u64, reason: &str) {
        let text = format!("the model's response failed: {reason}");
        self.push(block(agent, BlockKind::Notice, text, false));
        self.failed.push((agent, request, reason.to_owned()));
    }

    /// The main agent holds `skill` from now on.
    pub(super) fn holds(&mut self, agent: AgentId, skill: Option<&str>) {
        if agent == AgentId::MAIN {
            self.loaded.extend(skill.map(str::to_owned));
        }
    }

    pub(super) fn operator_loaded(&mut self, skill: &str, text: &str) {
        self.injected(AgentId::MAIN, &format!("skill:{skill}"), text);
        if let Some(block) = self.blocks.last_mut() {
            block.head.push_str(" · loaded by you");
        }
    }

    /// Put a report under what is shown. It is the operator's alone: no
    /// event, no journal line, nothing for the model. A reply being written
    /// goes on in its own block, above it.
    pub fn report(&mut self, title: &str, facts: Vec<Fact>) {
        self.blocks.push(Block {
            facts,
            ..block(AgentId::MAIN, BlockKind::Report, title.to_owned(), false)
        });
    }
}
