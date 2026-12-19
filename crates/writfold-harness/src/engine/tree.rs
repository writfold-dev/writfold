//! The work tree an agent works in.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tree {
    /// The session's own, which one live agent at a time may write
    /// ([`writfold_core::native::fleet`]).
    Shared,
    /// A tree of its own, numbered by `fleet::fresh`.
    Own(u64),
}

impl super::Engine {
    /// Say that the host can give a child a tree of its own (#526).
    pub fn with_own_trees(mut self) -> Self {
        self.own_trees = true;
        self
    }

    /// The tree an agent works in.
    pub fn tree_of(&self, agent: super::AgentId) -> Option<Tree> {
        self.agents.get(&agent).map(|state| state.tree)
    }
}
