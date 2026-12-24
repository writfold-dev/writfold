//! Repositories read side by side (#1212): at most a few at a time, the
//! results in repository order. What repositories share, the number of cited
//! revisions a run may still follow through renames, is taken in that order
//! too, so the answer does not depend on which finished first.
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};

/// The revisions left to follow, and whose turn it is to take some.
pub(super) struct Shared {
    state: Mutex<(usize, usize)>,
    passed: Condvar,
}

/// One repository's turn. It passes when used, or when dropped unused.
pub(super) struct Turn<'a> {
    shared: &'a Shared,
    at: usize,
    used: Cell<bool>,
}

impl Turn<'_> {
    /// Take from what is left, once every repository before this one has.
    pub(super) fn take<T>(&self, take: impl FnOnce(&mut usize) -> T) -> T {
        let state = self.shared.state.lock();
        let state = state.unwrap_or_else(PoisonError::into_inner);
        let used = self.used.replace(true);
        let at = self.at;
        let mut state = self
            .shared
            .passed
            .wait_while(state, |(next, _)| !used && *next < at)
            .unwrap_or_else(PoisonError::into_inner);
        let taken = take(&mut state.1);
        if !used {
            state.0 = at + 1;
            self.shared.passed.notify_all();
        }
        taken
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        if !self.used.get() {
            self.take(|_| ());
        }
    }
}

/// `work` on every job, at most `at_once` at a time, `left` shared in the
/// jobs' order; the results are in that order.
pub(super) fn run<J: Sync, T: Send>(
    jobs: &[J],
    at_once: usize,
    left: usize,
    work: impl Fn(&J, &Turn<'_>) -> T + Sync,
) -> Vec<T> {
    let shared = Shared {
        state: Mutex::new((0, left)),
        passed: Condvar::new(),
    };
    let next = AtomicUsize::new(0);
    let worker = || {
        let mut done = Vec::new();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(job) = jobs.get(at) else {
                return done;
            };
            let turn = Turn {
                shared: &shared,
                at,
                used: Cell::new(false),
            };
            done.push((at, work(job, &turn)));
        }
    };
    let workers = at_once.min(jobs.len());
    let mut done = if workers <= 1 {
        worker()
    } else {
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..workers).map(|_| scope.spawn(worker)).collect();
            workers
                .into_iter()
                .flat_map(|worker| {
                    worker
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                })
                .collect()
        })
    };
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, found)| found).collect()
}
