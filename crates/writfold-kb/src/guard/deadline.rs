//! One-shot deadline settlement between a guard hook thread and its worker
//! (#1394): once the deadline settles the outcome, a late answer from the
//! abandoned worker is rejected and never observed; when the worker decides
//! before settlement, its answer is taken exactly once.
#[cfg(all(test, loom))]
use loom::sync::{Arc, Condvar, Mutex};
#[cfg(not(all(test, loom)))]
use std::sync::{Arc, Condvar, Mutex};

/// What the waiter observes once the deadline race settles.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Settled<P, A> {
    /// The worker finished before the deadline.
    Decided(A),
    /// The deadline fired first; carries the latest progress reported.
    TimedOut(P),
    /// The worker stopped without deciding; carries the latest progress.
    Stopped(P),
}

struct Inner<P, A> {
    progress: Option<P>,
    answer: Option<A>,
    worker_done: bool,
    settled: bool,
}

/// Shared settlement slot between a guard hook and its worker thread.
pub(crate) struct Slot<P, A> {
    state: Mutex<Inner<P, A>>,
    wake: Condvar,
}

/// Shared handle to a settlement slot (swapped to `loom::sync::Arc` under `--cfg loom`).
pub(crate) type Shared<P, A> = Arc<Slot<P, A>>;

impl<P, A> Slot<P, A> {
    pub(crate) fn new(initial: P) -> Shared<P, A> {
        Arc::new(Self {
            state: Mutex::new(Inner {
                progress: Some(initial),
                answer: None,
                worker_done: false,
                settled: false,
            }),
            wake: Condvar::new(),
        })
    }

    /// Create a matched `(waiter, worker)` pair sharing one settlement slot.
    pub(crate) fn pair(initial: P) -> (Shared<P, A>, Shared<P, A>) {
        let slot = Self::new(initial);
        let worker = Arc::clone(&slot);
        (slot, worker)
    }

    /// Record intermediate progress from the worker; ignored once settled.
    pub(crate) fn note(&self, progress: P) -> bool {
        let Ok(mut g) = self.state.lock() else {
            return false;
        };
        if g.settled || g.answer.is_some() {
            return false;
        }
        g.progress = Some(progress);
        true
    }

    /// Post the final answer from the worker. Returns `false` if the waiter
    /// already settled at the deadline (late answer discarded).
    pub(crate) fn decide(&self, answer: A) -> bool {
        let Ok(mut g) = self.state.lock() else {
            return false;
        };
        if g.settled || g.answer.is_some() {
            return false;
        }
        g.answer = Some(answer);
        g.worker_done = true;
        self.wake.notify_all();
        true
    }

    /// Mark the worker exited without deciding.
    pub(crate) fn stop(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.worker_done = true;
            self.wake.notify_all();
        }
    }

    /// Wait up to `limit` for the worker to finish, then settle once.
    /// Any late answer posted after settlement is discarded.
    #[cfg(not(all(test, loom)))]
    pub(crate) fn wait_timeout(&self, limit: std::time::Duration) -> Option<Settled<P, A>> {
        let began = std::time::Instant::now();
        let Ok(mut g) = self.state.lock() else {
            return None;
        };
        while !g.settled && g.answer.is_none() && !g.worker_done {
            let left = limit.saturating_sub(began.elapsed());
            if left.is_zero() {
                break;
            }
            let Ok((next, wait)) = self.wake.wait_timeout(g, left) else {
                return None;
            };
            g = next;
            if wait.timed_out() {
                break;
            }
        }
        if g.settled {
            return None;
        }
        g.settled = true;
        if let Some(answer) = g.answer.take() {
            return Some(Settled::Decided(answer));
        }
        let progress = g.progress.take()?;
        Some(if g.worker_done {
            Settled::Stopped(progress)
        } else {
            Settled::TimedOut(progress)
        })
    }

    /// Under `loom`, no wall clock exists: settling at timeout models the
    /// immediate deadline race.
    #[cfg(all(test, loom))]
    pub(crate) fn wait_timeout(&self, _limit: std::time::Duration) -> Option<Settled<P, A>> {
        self.settle_at_deadline()
    }

    /// Settle immediately at the deadline (or return the worker's answer if it
    /// already arrived before the lock). Never returns a late answer posted
    /// after settlement.
    #[cfg(test)]
    pub(crate) fn settle_at_deadline(&self) -> Option<Settled<P, A>> {
        let Ok(mut g) = self.state.lock() else {
            return None;
        };
        if g.settled {
            return None;
        }
        g.settled = true;
        if let Some(answer) = g.answer.take() {
            return Some(Settled::Decided(answer));
        }
        let progress = g.progress.take()?;
        Some(if g.worker_done {
            Settled::Stopped(progress)
        } else {
            Settled::TimedOut(progress)
        })
    }

    /// Wait until the worker finishes (decides or stops) and settle once.
    #[cfg(all(test, loom))]
    pub(crate) fn wait_settled(&self) -> Option<Settled<P, A>> {
        let Ok(mut g) = self.state.lock() else {
            return None;
        };
        while !g.settled && g.answer.is_none() && !g.worker_done {
            let Ok(next) = self.wake.wait(g) else {
                return None;
            };
            g = next;
        }
        if g.settled {
            return None;
        }
        g.settled = true;
        if let Some(answer) = g.answer.take() {
            Some(Settled::Decided(answer))
        } else {
            Some(Settled::Stopped(g.progress.take()?))
        }
    }
}

#[cfg(all(test, not(loom)))]
mod tests {
    use super::{Settled, Slot};

    #[test]
    fn late_answer_after_deadline_is_rejected_and_settlement_happens_once() {
        let slot = Slot::<&str, u32>::new("nothing");
        assert!(slot.note("matched"));
        assert_eq!(
            slot.settle_at_deadline(),
            Some(Settled::TimedOut("matched"))
        );
        // A second settlement or late worker answer is refused.
        assert_eq!(slot.settle_at_deadline(), None);
        assert!(!slot.decide(42));
        assert!(!slot.note("late"));
    }

    #[test]
    fn answer_before_deadline_wins_and_prevents_second_decision() {
        let slot = Slot::<&str, u32>::new("nothing");
        assert!(slot.decide(7));
        assert!(!slot.decide(8));
        assert_eq!(slot.settle_at_deadline(), Some(Settled::Decided(7)));
        assert_eq!(slot.settle_at_deadline(), None);
    }
}

#[cfg(all(test, loom))]
mod interleavings {
    use super::{Settled, Slot};
    use loom::sync::Arc;
    use loom::thread;

    #[test]
    fn deadline_races_worker_answer_exclusively() {
        loom::model(|| {
            let slot = Slot::<u8, u8>::new(0);
            let w = Arc::clone(&slot);
            let t = thread::spawn(move || {
                w.note(1);
                w.decide(99)
            });
            let outcome = slot.settle_at_deadline();
            let accepted = t.join().ok().unwrap_or(false);
            let valid = match outcome {
                Some(Settled::Decided(99)) => accepted,
                Some(Settled::TimedOut(0 | 1)) => !accepted,
                _ => false,
            };
            assert!(
                valid,
                "unexpected settlement: {outcome:?} accepted={accepted}"
            );
            assert_eq!(slot.settle_at_deadline(), None);
        });
    }

    #[test]
    fn worker_stop_without_answer_preserves_progress() {
        loom::model(|| {
            let slot = Slot::<u8, u8>::new(0);
            let w = Arc::clone(&slot);
            let t = thread::spawn(move || {
                w.note(2);
                w.stop();
            });
            let outcome = slot.wait_settled();
            let _ = t.join();
            assert_eq!(outcome, Some(Settled::Stopped(2)));
        });
    }

    #[test]
    fn worker_answer_observed_by_waiter_once() {
        loom::model(|| {
            let slot = Slot::<u8, u8>::new(0);
            let w = Arc::clone(&slot);
            let t = thread::spawn(move || w.decide(7));
            let outcome = slot.wait_settled();
            let accepted = t.join().ok().unwrap_or(false);
            assert!(accepted);
            assert_eq!(outcome, Some(Settled::Decided(7)));
            assert_eq!(slot.settle_at_deadline(), None);
        });
    }

    #[test]
    fn late_answer_after_deadline_is_never_accepted() {
        loom::model(|| {
            let slot = Slot::<u8, u8>::new(0);
            assert_eq!(slot.settle_at_deadline(), Some(Settled::TimedOut(0)));
            let w = Arc::clone(&slot);
            let t = thread::spawn(move || w.decide(55));
            let accepted = t.join().ok().unwrap_or(true);
            assert!(!accepted);
        });
    }
}
