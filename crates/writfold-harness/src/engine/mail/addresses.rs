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
        let mut address = base.clone();
        let mut number = 1_u32;
        while self.agents.values().any(|state| state.address == address) {
            number = number.saturating_add(1);
            address = format!("{base}#{number}");
        }
        address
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

    /// The agents `address` names: the one that has it, else those that had
    /// it by the former rule.
    pub(crate) fn at_address(&self, address: &str) -> Vec<(AgentId, &Agent)> {
        let by = |old: bool| {
            (self.agents.iter())
                .filter(move |(_, state)| {
                    let held = if old { &state.former } else { &state.address };
                    held == address
                })
                .map(|(id, state)| (*id, state))
                .collect::<Vec<_>>()
        };
        match by(false) {
            now if now.is_empty() => by(true),
            now => now,
        }
    }
}
