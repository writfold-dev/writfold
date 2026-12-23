//! A call's block: it starts, its output streams in, it returns.
use super::{Block, BlockKind, Scene, block, called};
use writfold_harness::{
    did::Did,
    engine::UNCERTAIN,
    event::Count,
    id::{AgentId, CallId},
    tool::Status,
};

/// After how many seconds a running call says how long it has taken.
pub const RUNS_LONG: u64 = 3;

/// A call that ended without an outcome and may have changed something.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Unsure {
    pub call: CallId,
    /// Its tool and subject, as its block heads them.
    pub head: String,
    /// It was counted in an earlier sitting.
    pub earlier: bool,
}

impl Scene {
    pub(super) fn call(&mut self, call: CallId) -> Option<&mut Block> {
        self.blocks
            .iter_mut()
            .rev()
            .find(|block| block.call == Some(call))
    }

    pub(super) fn started(&mut self, agent: AgentId, call: CallId, tool: &str, subject: &str) {
        let mut fresh = block(agent, BlockKind::Call, called(tool, subject), true);
        fresh.call = Some(call);
        self.push(fresh);
        self.status(agent, self.at_work(agent), true);
    }

    /// The time now, for the agents and for the calls that run (#871): whether a call's row of
    /// how long it has taken is a new one.
    pub fn clock(&mut self, now_ms: u64) -> bool {
        self.time_agents(now_ms);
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

    /// The count was carried into this sitting, or ended (#972).
    pub(super) fn counted(&mut self, count: Count) {
        match count {
            Count::Carried => self.uncertain.iter_mut().for_each(|one| one.earlier = true),
            Count::Dismissed => self.uncertain.clear(),
        }
    }

    /// A task of an earlier sitting whose end nobody saw (#989).
    pub(super) fn lost(&mut self, call: CallId, head: &str) {
        self.uncertain.push(Unsure {
            call,
            head: head.to_owned(),
            earlier: true,
        });
    }

    pub(super) fn finished(&mut self, call: CallId, status: Status, trailer: &str, did: &[Did]) {
        if trailer == UNCERTAIN {
            let head = self.call(call).map(|block| block.head.clone());
            self.uncertain.push(Unsure {
                call,
                head: head.unwrap_or_default(),
                earlier: false,
            });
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
            if self.working(agent) {
                self.status(agent, self.at_work(agent), true);
            }
        }
    }
}
