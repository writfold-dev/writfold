//! Background tasks at the engine's edge (#989): what the host found, and
//! what it is to do. Every decision between the two is `native::task`'s.
//!
//! A fact carries only what the host alone knows. What the call asks for,
//! what was approved of it, the folders it names and what its agent holds
//! the engine reads from its own state.
use crate::id::CallId;
use writfold_core::native::task::{How, Limits, Refusal};

/// The limits a task starts under, from the settings in force then. They are
/// in its start line, so a replay under other settings decides the same.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Bounds {
    pub limits: Limits,
    /// The task's life, in seconds.
    pub life_s: u64,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            limits: Limits {
                session: 4,
                agent: 2,
            },
            life_s: 8 * 60 * 60,
        }
    }
}

/// A fact about a task. Journaled and applied like any event, so a replay
/// holds the same tasks. A [`TaskFact::Start`] line is the task's start,
/// on disk before its process starts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TaskFact {
    /// Said before the verdict of a call that would leave its command
    /// running: what the box about it names.
    Foreseen {
        call: CallId,
        /// The ignored folders it would write, and its life in seconds.
        writable: Vec<String>,
        life_s: u64,
    },
    /// The running call `call` asks to leave its command running.
    Start {
        call: CallId,
        /// Containment works on this machine.
        contained: bool,
        /// The top-level folders Git ignores, as they stand now.
        ignored: Vec<String>,
        bounds: Bounds,
    },
    /// The running call `call` asks to read task `id`, or with `stop` to
    /// end it.
    Ask { call: CallId, id: u64, stop: bool },
    /// The result of the running call `call` says how task `id` ended: once
    /// it is released to the task's owner, the end is told.
    Heard { call: CallId, id: u64 },
    /// The command exited and its output is at its end, or `whole` is false.
    Exited {
        id: u64,
        code: i32,
        whole: bool,
        /// How long it ran, and how many lines it wrote.
        ran_s: u64,
        lines: u64,
    },
    /// The task's start could not be carried out, and why.
    NotStarted { id: u64, why: String },
    /// The operator's stop.
    Stop { id: u64 },
    /// How long the task has run, on a clock that does not jump.
    Clock { id: u64, ran_s: u64 },
    /// The session is idle and nothing of the operator's is waiting: start
    /// a turn if an end may wake the model.
    Wake,
}

/// Why a call about a task is refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Why {
    /// The command is not left running.
    Start(Refusal),
    NoSuchTask,
    /// Another agent's task.
    NotYours,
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
    /// Answer `call` with task `id`'s output, and its end if it has one.
    Show {
        call: CallId,
        id: u64,
        ended: Option<How>,
        /// Why it never ran.
        unstarted: Option<String>,
    },
    Refused {
        call: CallId,
        why: Why,
    },
    /// The task ended by a decision: kill its processes and take no more
    /// of its output.
    Kill {
        id: u64,
    },
}

/// One background task as its row is drawn. A host-side view only, like
/// the branch: nothing of it reaches a request or the journal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskLine {
    pub id: u64,
    pub command: String,
    /// How it ended, in words, and whether that is no failure; none while
    /// it runs.
    pub ended: Option<(bool, String)>,
    /// How long it has run, by the clock that bounds it, and its lines.
    pub age_s: u64,
    pub lines: u64,
    /// The last line it wrote: untrusted bytes, escaped where drawn.
    pub last: String,
}
