//! When the reads of Git that a thread's caller bounds have ended (#1550).
//!
//! A hook that a host ends at a timeout reads Git several times, and each
//! read has a limit of its own: the KB's, and the configuration listing
//! before each start. A Git that does not answer would be left behind, for
//! it runs in a process group of its own. So the caller names one instant,
//! and every such read on its thread has ended by it, its group with it.
use std::sync::{Mutex, PoisonError};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

/// By thread: a host that runs hooks in its own process runs several.
static ENDS: Mutex<Vec<(ThreadId, Instant)>> = Mutex::new(Vec::new());

/// The instant the reads of Git on this thread end at; `None`: nobody set
/// one.
pub fn end() -> Option<Instant> {
    let me = std::thread::current().id();
    let ends = ENDS.lock().unwrap_or_else(PoisonError::into_inner);
    ends.iter().find(|(id, _)| *id == me).map(|(_, end)| *end)
}

/// A read's own `deadline`, or the thread's instant when that is earlier.
pub fn by(deadline: Instant) -> Instant {
    end().map_or(deadline, |end| end.min(deadline))
}

/// The instant for a thread that its caller abandons after `limit`: before
/// the caller stops waiting, so that its Git is ended while the process
/// still runs, and no later than the caller's own.
pub fn abandoned(limit: Duration) -> Instant {
    let margin = limit
        .checked_div(8)
        .unwrap_or(limit)
        .max(Duration::from_millis(100));
    let now = Instant::now();
    by(now.checked_add(limit.saturating_sub(margin)).unwrap_or(now))
}

/// Whether that instant has passed: what failed since may have failed
/// for that.
pub fn over() -> bool {
    end().is_some_and(|end| Instant::now() >= end)
}

/// The reads of Git on this thread end at `end` while this lives. A
/// thread that the caller starts is given its instant ([`end`]).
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
