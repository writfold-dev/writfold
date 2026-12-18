//! Host-assigned identities. A model never chooses one.

/// One agent in a session: the main conversation is `AgentId(0)`.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AgentId(pub u32);

/// One requested tool call, unique within a session.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CallId(pub u64);

impl AgentId {
    /// The main conversation.
    pub const MAIN: AgentId = AgentId(0);
}
