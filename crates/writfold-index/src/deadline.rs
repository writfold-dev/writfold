//! Per-thread guard-hook wait budget shared by [`crate::workspace::budgets`]
//! and [`crate::index::wait`].
use std::sync::{Mutex, PoisonError};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(crate) struct Hook {
    pub(crate) left: Duration,
    pub(crate) until: Option<Instant>,
    /// A guard's hook, whose reads come out of `left` too. A verb that
    /// writes is not: its reads wait as a command's do.
    pub(crate) reads: bool,
}

/// Per-thread hook state (kept as a list rather than `thread_local!`).
pub(crate) struct Left(pub(crate) Mutex<Vec<(ThreadId, Hook)>>);

pub(crate) static LEFT: Left = Left(Mutex::new(Vec::new()));

impl Left {
    pub(crate) fn hook(&self) -> Option<Hook> {
        let me = std::thread::current().id();
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.iter().find(|(id, _)| *id == me).map(|(_, hook)| *hook)
    }

    pub(crate) fn get(&self) -> Option<Duration> {
        self.hook().map(|hook| hook.left)
    }

    pub(crate) fn set(&self, hook: Option<Hook>) {
        let me = std::thread::current().id();
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|(id, _)| *id != me);
        if let Some(hook) = hook {
            all.push((me, hook));
        }
    }
}

/// What the hook of the guard on this thread has left for work; `None`
/// outside one.
pub fn work_left() -> Option<Duration> {
    let until = LEFT.hook()?.until?;
    Some(until.saturating_duration_since(Instant::now()))
}
