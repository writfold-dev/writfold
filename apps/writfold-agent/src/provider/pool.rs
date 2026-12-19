//! The provider's requests in flight, bounded (#532). A child is an entry
//! in the engine's map, not a thread: the requests of the agents that are
//! ready together wait their turn here, `WIDTH` at a time, started in the
//! order they were given and answered in it.
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

/// How many requests may be in flight at once.
pub const WIDTH: usize = 8;

/// Run `work` over `jobs`, at most `width` at a time. A job is claimed in
/// the order given, so no job starts before the ones ahead of it have been
/// claimed; the results come back in that order. A job that panics is
/// `None`.
pub fn in_order<J: Send, R: Send>(
    jobs: Vec<J>,
    width: usize,
    work: impl Fn(J) -> R + Sync,
) -> Vec<Option<R>> {
    let total = jobs.len();
    let jobs: Vec<Mutex<Option<J>>> = jobs.into_iter().map(|j| Mutex::new(Some(j))).collect();
    let done: Vec<Mutex<Option<R>>> = (0..total).map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..width.max(1).min(total) {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::SeqCst);
                    let Some(slot) = jobs.get(at) else { break };
                    let job = slot.lock().ok().and_then(|mut held| held.take());
                    if let Some(job) = job
                        && let Ok(result) = catch_unwind(AssertUnwindSafe(|| work(job)))
                        && let Some(Ok(mut put)) = done.get(at).map(Mutex::lock)
                    {
                        *put = Some(result);
                    }
                }
            });
        }
    });
    done.into_iter()
        .map(|slot| slot.into_inner().ok().flatten())
        .collect()
}
