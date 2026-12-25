//! When the reads of Git of a hook that is not the guard's end (#1550).
//!
//! The guard's hooks have one time for all their work ([`super::Whole`]).
//! The others read Git too, several times in a row, and a host ends them
//! at its own timeout, which leaves a Git that does not answer behind: it
//! runs in a process group of its own. So each has one instant by which
//! every read of Git it started has ended, its group with it. Nothing
//! else of the hook is bounded by it.
use std::sync::{Mutex, PoisonError};
use std::thread::ThreadId;
use std::time::Instant;

/// By thread, as [`super::Whole`] keeps its time, and for the same reasons.
static ENDS: Mutex<Vec<(ThreadId, Instant)>> = Mutex::new(Vec::new());

/// The instant the reads of Git on this thread end at; `None`: no hook
/// set one.
pub fn end() -> Option<Instant> {
    let me = std::thread::current().id();
    let ends = ENDS.lock().unwrap_or_else(PoisonError::into_inner);
    ends.iter().find(|(id, _)| *id == me).map(|(_, end)| *end)
}

/// Whether that instant has passed: what failed since may have failed
/// for that.
pub fn over() -> bool {
    end().is_some_and(|end| Instant::now() >= end)
}

/// The reads of Git on this thread end at `end` while this lives. A
/// thread that a hook starts is given the hook's ([`end`]).
pub struct Reads(bool);

impl Reads {
    pub fn until(end: Option<Instant>) -> Self {
        let Some(end) = end else { return Self(false) };
        let me = std::thread::current().id();
        let mut ends = ENDS.lock().unwrap_or_else(PoisonError::into_inner);
        let first = !ends.iter().any(|(id, _)| *id == me);
        if first {
            ends.push((me, end));
        }
        Self(first)
    }
}

impl Drop for Reads {
    fn drop(&mut self) {
        if self.0 {
            let me = std::thread::current().id();
            let mut ends = ENDS.lock().unwrap_or_else(PoisonError::into_inner);
            ends.retain(|(id, _)| *id != me);
        }
    }
}
