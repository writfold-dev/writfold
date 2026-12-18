//! Host-assigned identities. A model never chooses one.

/// One agent in a session: the main conversation is `AgentId(0)`.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AgentId(pub u32);

/// One requested tool call, unique within a session (the proved turn
/// kernel's identity).
pub use writfold_core::native::turn::CallId;

impl AgentId {
    /// The main conversation.
    pub const MAIN: AgentId = AgentId(0);
}
