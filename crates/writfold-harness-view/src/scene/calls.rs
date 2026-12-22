//! A call's block: it starts, its output streams in, it returns.
use super::{Block, BlockKind, Scene, block, called};
use writfold_harness::{
    did::Did,
    engine::UNCERTAIN,
    id::{AgentId, CallId},
    tool::Status,
};

/// After how many seconds a running call says how long it has taken.
pub const RUNS_LONG: u64 = 3;

impl Scene {
    pub(super) fn call(&mut self, call: CallId) -> Option<&mut Block> {
        self.blocks
            .iter_mut()
            .rev()
            .find(|block| block.call == Some(call))
    }

    pub(super) fn started(&mut self, agent: AgentId, call: CallId, tool: &str, subject: &str) {
        let head = called(tool, subject);
        self.status(agent, head.clone(), true);
        let mut fresh = block(agent, BlockKind::Call, head, true);
        fresh.call = Some(call);
        self.push(fresh);
    }

    /// The time now, for the calls that run (#871): whether a call's row of
    /// how long it has taken is a new one.
    pub fn clock(&mut self, now_ms: u64) -> bool {
        let mut moved = false;
        let running = |block: &&mut Block| block.open && block.kind == BlockKind::Call;
        for block in self.blocks.iter_mut().filter(running) {
            let since = *block.since.get_or_insert(now_ms);
            let ran = now_ms.saturating_sub(since).div_euclid(1_000);
            if ran != block.ran_s {
                block.ran_s = ran;
                block.rev = block.rev.wrapping_add(1);
                moved |= ran >= RUNS_LONG;
            }
        }
        moved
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
