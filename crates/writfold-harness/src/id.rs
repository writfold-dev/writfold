//! Host-assigned identities. A model never chooses one.

/// One agent in a session: the main conversation is `AgentId(0)`.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AgentId(pub u32);

/// One requested tool call, and one wait on a site, each unique within a
/// session (the proved turn kernel's identities).
pub use writfold_core::native::turn::{CallId, Consult};

impl AgentId {
    /// The main conversation.
    pub const MAIN: AgentId = AgentId(0);
}

/// One request to the operator, assigned by the host and never reused in a
/// session (`one_answer`, #546).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct RequestId(pub u64);

/// One context cut attempt, assigned by the engine so a summary answer
/// belongs only to its own cut (#1588, `SummaryIsOwn`).
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CutId(pub u64);
