//! Background task events, configuration, and views (#989, #950, #1604).
use crate::id::AgentId;
use writfold_core::native::task::How;
pub use writfold_core::native::task::{How as TaskHow, Sitting, Stopper};

/// Effective `[tasks]` configuration for a session (#989).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TaskConfig {
    pub on: bool,
    pub session: usize,
    pub agent: usize,
    pub hours: u64,
    pub wake: bool,
    pub wakes: u32,
    pub sitting: Sitting,
}

impl Default for TaskConfig {
    fn default() -> Self {
        TaskConfig {
            on: false,
            session: 4,
            agent: 2,
            hours: 8,
            wake: true,
            wakes: 3,
            sitting: Sitting::Terminal,
        }
    }
}

/// Inputs that advance background task state inside the engine (#989).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TaskEvent {
    Configure(TaskConfig),
    Start {
        id: u64,
        owner: AgentId,
        command: String,
        why: String,
        marked: bool,
        attended: bool,
        started_ms: u64,
    },
    Output {
        id: u64,
        lines: u64,
        last_line: String,
    },
    End {
        id: u64,
        how: How,
        ended_ms: u64,
    },
    Stop {
        id: u64,
        by: Stopper,
    },
    Clock {
        id: u64,
        ran: u64,
        limit: u64,
    },
    NotStarted {
        id: u64,
    },
    Noted {
        id: u64,
        reader: AgentId,
    },
    /// Re-check whether an ended marked task may wake the main agent (e.g.
    /// after typing grace elapses, #950).
    Wake,
}

/// Presentation views emitted for background tasks (#950, #1604).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TaskView {
    Started {
        id: u64,
        owner: AgentId,
        command: String,
        why: String,
        marked: bool,
        started_ms: u64,
    },
    Output {
        id: u64,
        lines: u64,
        last_line: String,
    },
    Ended {
        id: u64,
        how: How,
        ended_ms: u64,
    },
    Woken {
        note: String,
        wake_num: Option<u32>,
        wake_limit: u32,
    },
    Held {
        wakes: u32,
        limit: u32,
    },
}

/// Human-readable description of how a background task ended (#950, #989).
pub fn how_words(how: How) -> String {
    match how {
        How::Exit { code, whole } => match whole {
            true => format!("exit {code}"),
            false => format!("exit {code} (output truncated)"),
        },
        How::Stopped(Stopper::Operator) => "stopped by you".to_owned(),
        How::Stopped(Stopper::Agent(0)) => "stopped by main".to_owned(),
        How::Stopped(Stopper::Agent(n)) => format!("stopped by agent {n}"),
        How::OwnerEnded => "ended with owner".to_owned(),
        How::SessionEnded => "ended with session".to_owned(),
        How::Limit => "stopped at time limit".to_owned(),
        How::Lost => "lost when session ended".to_owned(),
        How::NotStarted => "did not start".to_owned(),
    }
}
