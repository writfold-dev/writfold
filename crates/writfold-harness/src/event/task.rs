//! Background tasks at the engine's edge (#989): what the host found, and
//! what it is to do. Every decision between the two is `native::task`'s.
use crate::id::{AgentId, CallId};
use writfold_core::native::run::Reach;
use writfold_core::native::task::Refusal;

/// A fact about a task. Journaled and applied like any event, so a replay
/// holds the same tasks. A [`TaskFact::Start`] line is the task's start,
/// on disk before its process starts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TaskFact {
    /// The running call `call` asks to leave its command running.
    Start {
        call: CallId,
        /// Containment works on this machine.
        contained: bool,
        /// What the call asks to reach.
        reach: Reach,
        /// The operator approved this exact call, as one that stays.
        approved: bool,
        /// A folder the call names is asked for writing.
        writes_named: bool,
        /// The top-level folders Git ignores, as they stand now.
        ignored: Vec<String>,
    },
    /// The command exited and its output is at its end, or `whole` is false.
    Exited { id: u64, code: i32, whole: bool },
    /// A stop: by an agent, or by the operator (`None`).
    Stop { id: u64, by: Option<AgentId> },
    /// How long the task has run, on a clock that does not jump.
    Clock { id: u64, ran_s: u64 },
}

/// What the host does about a task.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TaskOrder {
    /// Start the command of `call` as task `id`, the work tree read-only.
    Start {
        call: CallId,
        id: u64,
        command: String,
        writable: Vec<String>,
        network: bool,
    },
    /// The call's command is not left running, and why.
    Refused { call: CallId, why: Refusal },
    /// The task ended by a decision: kill its processes and take no more
    /// of its output.
    Kill { id: u64 },
}
