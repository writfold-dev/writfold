//! The address of each agent: given once, and how it is found again.
use crate::engine::{Agent, Engine};
use crate::id::AgentId;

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
            if state.address == base {
                taken.push(1);
            } else if let Some(rest) = state.address.strip_prefix(&base)
                && let Some(num) = rest.strip_prefix('#')
                && let Ok(n) = num.parse::<u32>()
            {
                taken.push(n);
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
