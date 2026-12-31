//! An agent's row: how it is named, what it is doing, how long it has been
//! at it.
use super::{AgentRow, BlockKind, Scene};
use writfold_harness::{event::Spent, id::AgentId, turn::Ended};

impl Scene {
    /// An agent's turn is over. After the main agent's the rows are
    /// measured anew (#1130).
    pub(super) fn agent_done(&mut self, agent: AgentId, how: Ended) {
        if agent == AgentId::MAIN {
            self.held.take();
        }
        self.turn_ended(agent, how);
    }

    /// An ended child's row says where it ran and what it was granted.
    pub(super) fn ran(&mut self, agent: AgentId, line: &str) {
        if let Some(row) = self.agents.iter_mut().find(|row| row.agent == agent) {
            row.status = format!("{} · {line}", row.status);
        }
    }

    /// An agent joins. A second of one name under one parent is `name#2`,
    /// as in the address mail uses.
    pub(super) fn added(&mut self, agent: AgentId, parent: Option<AgentId>, name: &str) {
        let tagged = format!("{name}#");
        let taken = (self.agents.iter())
            .filter(|row| row.parent == parent)
            .filter(|row| row.name == name || row.name.starts_with(&tagged))
            .count();
        let status = if parent.is_some() { "starting" } else { "idle" };
        self.agents.push(AgentRow {
            agent,
            parent,
            name: match taken {
                0 => name.to_owned(),
                more => format!("{name}#{}", more.saturating_add(1)),
            },
            status: status.to_owned(),
            active: false,
            tokens: None,
            context: None,
            spent: Spent::default(),
            first_input: None,
            ended: None,
            retired: false,
            mail: 0,
            before: 0,
            began: None,
            stopped: None,
            limits: None,
        });
    }

    /// What an agent does while its calls run: the newest call, or whom it
    /// waits for when every one of them is a spawn.
    pub(super) fn at_work(&self, agent: AgentId) -> String {
        let mut open = (self.blocks.iter().rev())
            .take_while(|block| block.agent != agent || block.kind != BlockKind::Prompt)
            .filter(|block| block.agent == agent && block.open && block.call.is_some())
            .map(|block| block.head.as_str());
        let Some(newest) = open.next() else {
            return "thinking".to_owned();
        };
        let child = |head: &str| {
            let name = head.strip_prefix("Spawn(")?.strip_suffix(')')?;
            Some(name.to_owned())
        };
        let Some(name) = child(newest) else {
            return crate::layout::fold::one_line(newest);
        };
        let mut children = 1_usize;
        for head in open {
            if child(head).is_none() {
                return crate::layout::fold::one_line(newest);
            }
            children = children.saturating_add(1);
        }
        match children {
            1 => format!("waiting on {name}"),
            more => format!("waiting on {more} agents"),
        }
    }

    /// The time now, for the agents: when each was first seen and when its
    /// turn ended.
    pub(super) fn time_agents(&mut self, now_ms: u64) {
        self.now_ms = now_ms;
        self.turn_since = (self.starting || self.working(AgentId::MAIN))
            .then(|| self.turn_since.unwrap_or(now_ms));
        for row in &mut self.agents {
            let since = *row.began.get_or_insert(now_ms);
            if row.ended.is_some() && !row.active {
                row.stopped.get_or_insert(now_ms.max(since));
            }
        }
    }

    /// When an agent's row says the next second. The root has a row only
    /// beside a child's.
    pub(super) fn agents_second(&self) -> Option<u64> {
        self.agents
            .iter()
            .find(|row| row.parent.is_some() && !row.retired)?;
        let next = |row: &AgentRow| {
            if row.retired || (row.parent.is_some() && row.stopped.is_some()) {
                return None;
            }
            let ran = self.time_of(row)?;
            let left = 1_000_u64.saturating_sub(ran.rem_euclid(1_000));
            Some(self.now_ms.saturating_add(left))
        };
        self.agents.iter().filter_map(next).min()
    }

    /// How long an agent has been at work, in milliseconds: a child since it
    /// was first seen, until its turn ended; the root since its turn began.
    /// Nothing before the edge gave a time.
    pub fn time_of(&self, row: &AgentRow) -> Option<u64> {
        let (since, until) = match row.parent {
            Some(_) => (row.began?, row.stopped.unwrap_or(self.now_ms)),
            None => (self.turn_since?, self.now_ms),
        };
        Some(until.saturating_sub(since))
    }
}
