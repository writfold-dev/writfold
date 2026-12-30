//! The address of each agent: given once, and how it is found again.
use crate::engine::{Agent, Engine};
use crate::id::{AgentId, CallId};

impl Engine {
    /// The address the host gives a new agent: its parent's address, a
    /// slash and its name; a second agent of the same name under the same
    /// parent is `name#2`, a third `name#3`. It is one no agent of the
    /// session has, ended ones included (`tests/names.rs`).
    pub(crate) fn address_for(&self, parent: Option<AgentId>, name: &str) -> String {
        let base = match parent.and_then(|id| self.agents.get(&id)) {
            Some(parent) => format!("{}/{name}", parent.address),
            None => name.to_owned(),
        };
        let mut taken = Vec::new();
        for state in self.agents.values() {
            let live = !state.finished;
            if state.address == base {
                taken.push(writfold_core::native::names::Holder { suffix: 1, live });
            } else if let Some(rest) = state.address.strip_prefix(&base)
                && let Some(num) = rest.strip_prefix('#')
                && let Ok(n) = num.parse::<u32>()
            {
                taken.push(writfold_core::native::names::Holder { suffix: n, live });
            }
        }
        match writfold_core::native::names::next_suffix(&taken) {
            1 => base,
            n => format!("{base}#{n}"),
        }
    }

    /// The address an agent had by the rule of 0.6.0-dev.91.7, which took
    /// a name as asked and counted rather than looked. A journal of that
    /// time mails these, and a resume applies its events again.
    pub(crate) fn former_address(&self, parent: Option<AgentId>, name: &str) -> String {
        let base = match parent.and_then(|id| self.agents.get(&id)) {
            Some(parent) => format!("{}/{name}", parent.former),
            None => name.to_owned(),
        };
        let tagged = format!("{base}#");
        let taken = (self.agents.values())
            .filter(|state| state.former == base || state.former.starts_with(&tagged))
            .count();
        match taken {
            0 => base,
            more => format!("{base}#{}", more.saturating_add(1)),
        }
    }

    /// Use exactly one namespace per sitting. A former name can be another
    /// child's address under the current rule, including one not born yet.
    pub(super) fn sitting_address<'a>(&self, state: &'a Agent) -> &'a str {
        if self.former_addresses {
            &state.former
        } else {
            &state.address
        }
    }

    pub(crate) fn at_address(&self, address: &str) -> Vec<(AgentId, &Agent)> {
        self.agents
            .iter()
            .filter(|(_, state)| self.sitting_address(state) == address)
            .map(|(id, state)| (*id, state))
            .collect()
    }
}

/// Global and per-agent 1-based call counters (#1838).
#[derive(Debug, Default)]
pub(crate) struct CallIds {
    next: u64,
    per_agent: std::collections::BTreeMap<AgentId, u64>,
    local: std::collections::BTreeMap<CallId, u64>,
}

impl CallIds {
    pub(crate) fn next_for(&mut self, agent: AgentId) -> CallId {
        self.next = self.next.saturating_add(1);
        let id = CallId(self.next);
        let count = self.per_agent.entry(agent).or_default();
        *count = count.saturating_add(1);
        self.local.insert(id, *count);
        id
    }

    pub(crate) fn local_of(&self, call: CallId) -> u64 {
        self.local.get(&call).copied().unwrap_or(call.0)
    }
}

/// The host-assigned path address of `agent` (`main`, `main/c0`, ...; #1838).
pub fn address_of(engine: &Engine, agent: AgentId) -> Option<&str> {
    engine
        .agents
        .get(&agent)
        .map(|state| state.address.as_str())
}

/// The parent of `agent`, if it is a child (#1838).
pub fn parent_of(engine: &Engine, agent: AgentId) -> Option<AgentId> {
    engine
        .agents
        .get(&agent)
        .and_then(|state| state.parent.map(|(id, _)| id))
}

/// The per-agent 1-based call number for `call` (#1838).
pub fn local_call_of(engine: &Engine, call: CallId) -> u64 {
    engine.call_ids.local_of(call)
}

/// Whether `agent` has finished its turn.
pub fn is_finished(engine: &Engine, agent: AgentId) -> bool {
    engine
        .agents
        .get(&agent)
        .is_some_and(|state| state.finished)
}

/// The number of requests `agent` has used so far.
pub fn requests_used(engine: &Engine, agent: AgentId) -> u64 {
    engine
        .agents
        .get(&agent)
        .map_or(0, |state| state.used.requests)
}
