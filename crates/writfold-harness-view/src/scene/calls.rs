//! A call's block: it starts, its output streams in, it returns.
use super::{Block, BlockKind, Scene, block, title};
use writfold_harness::{
    did::Did,
    engine::UNCERTAIN,
    id::{AgentId, CallId},
    tool::Status,
};

impl Scene {
    pub(super) fn call(&mut self, call: CallId) -> Option<&mut Block> {
        self.blocks
            .iter_mut()
            .rev()
            .find(|block| block.call == Some(call))
    }

    pub(super) fn started(&mut self, agent: AgentId, call: CallId, tool: &str, subject: &str) {
        let head = format!("{}({subject})", title(tool));
        self.status(agent, head.clone(), true);
        let mut fresh = block(agent, BlockKind::Call, head, true);
        fresh.call = Some(call);
        self.push(fresh);
    }

    pub(super) fn output(&mut self, call: CallId, chunk: &str) {
        if let Some(block) = self.call(call) {
            // Whole rows, with or without the last line end; tabs as spaces.
            let rows = (chunk.strip_suffix('\n').unwrap_or(chunk)).replace('\t', "    ");
            block.body.push_str(&rows);
            block.body.push('\n');
            block.lines = block.lines.saturating_add(rows.split('\n').count());
            block.rev = block.rev.wrapping_add(1);
        }
    }

    pub(super) fn finished(&mut self, call: CallId, status: Status, trailer: &str, did: &[Did]) {
        if trailer == UNCERTAIN {
            self.uncertain = self.uncertain.saturating_add(1);
        }
        if let Some(block) = self.call(call) {
            block.tail = trailer.to_owned();
            block.failed = status != Status::Ok || did.iter().any(|did| did.failed());
            block.did = did.to_vec();
            block.open = false;
            block.rev = block.rev.wrapping_add(1);
            let skill = (block.head.strip_prefix("Skill("))
                .and_then(|rest| rest.strip_suffix(')'))
                .filter(|_| status == Status::Ok)
                .map(str::to_owned);
            let agent = block.agent;
            self.holds(agent, skill.as_deref());
            // What the agent does now: another call of the batch, or it
            // waits for the model.
            let next = (self.blocks.iter().rev())
                .find(|other| other.agent == agent && other.open && other.call.is_some())
                .map_or_else(|| "thinking".to_owned(), |other| other.head.clone());
            if self.working(agent) {
                self.status(agent, next, true);
            }
        }
    }
}
