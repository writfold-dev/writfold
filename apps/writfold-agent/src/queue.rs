//! The edge's blocking intake (#471): the engine's bounded [`Intake`]
//! behind a lock, with a wake for the consumer when something is queued
//! and a wake for a producer when there is room. A lossless item whose
//! queue is full makes its producer wait; closing wakes everyone.
//!
//! The threads' interleavings are checked by loom (`RUSTFLAGS="--cfg loom"
//! cargo test -p writfold-agent --release queue`, a
//! non-default gate step), over small scenarios: "checked up to these", not proved. The default
//! tests run the same scenarios once with real threads.
//!
//! The edge's reader and loop talk through it, so what loom checks is the
//! real path.
#[cfg(loom)]
use loom::sync::{Arc, Condvar, Mutex, MutexGuard};
#[cfg(not(loom))]
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use writfold_harness::intake::{Class, Intake, Merge};

/// What a wait with a limit came back with.
#[derive(Debug, Eq, PartialEq)]
pub enum Taken<T> {
    Item(T),
    Timeout,
    /// Closed and drained.
    Closed,
}

struct State<T> {
    intake: Intake<T>,
    closed: bool,
}

struct Shared<T> {
    state: Mutex<State<T>>,
    /// Signalled when an item was queued or the queue closed.
    queued: Condvar,
    /// Signalled when an item was taken or the queue closed.
    room: Condvar,
}

/// A queue both ends of a thread pair hold: clone it for each.
pub struct Queue<T> {
    shared: Arc<Shared<T>>,
}

impl<T> Clone for Queue<T> {
    fn clone(&self) -> Self {
        Queue {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<T: Merge> Queue<T> {
    pub fn new(limit: usize) -> Self {
        Queue {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    intake: Intake::new(limit),
                    closed: false,
                }),
                queued: Condvar::new(),
                room: Condvar::new(),
            }),
        }
    }

    fn lock(&self) -> Option<MutexGuard<'_, State<T>>> {
        self.shared.state.lock().ok()
    }

    /// Queue an item, waiting while the queue is full. The item comes back
    /// when the queue is closed.
    pub fn send(&self, class: Class, item: T) -> Result<(), T> {
        let mut item = item;
        let Some(mut state) = self.lock() else {
            return Err(item);
        };
        loop {
            if state.closed {
                return Err(item);
            }
            match state.intake.push(class, item) {
                Ok(_) => {
                    drop(state);
                    self.shared.queued.notify_one();
                    return Ok(());
                }
                Err(back) => {
                    item = back;
                    state = match self.shared.room.wait(state) {
                        Ok(state) => state,
                        Err(_) => return Err(item),
                    };
                }
            }
        }
    }

    /// Queue a word that merges with one that waits, and never wait for room:
    /// a taker with a full queue is not asleep, and needs no word.
    pub fn nudge(&self, stream: u64, item: T) {
        let Some(mut state) = self.lock() else {
            return;
        };
        if !state.closed && state.intake.push(Class::Stream(stream), item).is_ok() {
            drop(state);
            self.shared.queued.notify_one();
        }
    }

    /// Whether an item waits.
    pub fn waiting(&self) -> bool {
        self.lock().is_some_and(|state| !state.intake.is_empty())
    }

    /// The oldest item, waiting for one; `None` once the queue is closed
    /// and drained.
    pub fn recv(&self) -> Option<T> {
        let mut state = self.lock()?;
        loop {
            if let Some(item) = state.intake.pop() {
                drop(state);
                self.shared.room.notify_one();
                return Some(item);
            }
            if state.closed {
                return None;
            }
            state = self.shared.queued.wait(state).ok()?;
        }
    }

    /// [`Queue::recv`], giving up after `limit`.
    pub fn recv_timeout(&self, limit: Duration) -> Taken<T> {
        self.recv_until(Instant::now() + limit)
    }

    /// [`Queue::recv`], giving up at `deadline`.
    pub fn recv_until(&self, deadline: Instant) -> Taken<T> {
        let Some(mut state) = self.lock() else {
            return Taken::Closed;
        };
        loop {
            if let Some(item) = state.intake.pop() {
                drop(state);
                self.shared.room.notify_one();
                return Taken::Item(item);
            }
            if state.closed {
                return Taken::Closed;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Taken::Timeout;
            }
            state = match self.shared.queued.wait_timeout(state, left) {
                Ok((state, _)) => state,
                Err(_) => return Taken::Closed,
            };
        }
    }

    /// No more items will be accepted; what waits can still be received.
    pub fn close(&self) {
        if let Some(mut state) = self.lock() {
            state.closed = true;
        }
        self.shared.queued.notify_all();
        self.shared.room.notify_all();
    }
}

/// The scenarios, written once over the sync primitives in scope: the
/// default build runs each once on real threads, loom over every
/// interleaving.
#[cfg(test)]
mod scenarios {
    use super::*;

    #[cfg(loom)]
    use loom::thread;
    #[cfg(not(loom))]
    use std::thread;

    /// Digits of one stream, merged oldest first.
    #[derive(Debug, Eq, PartialEq)]
    pub struct Digits(pub u32);

    impl Merge for Digits {
        fn merge(&mut self, later: Self) {
            self.0 = self.0.saturating_mul(10).saturating_add(later.0);
        }
    }

    /// Two lossless items through a queue of one: the producer waits for
    /// room, and the consumer sees both, in order.
    pub fn a_full_queue_makes_the_producer_wait_and_loses_nothing() {
        let queue = Queue::new(1);
        let producer = queue.clone();
        let sender = thread::spawn(move || {
            assert!(producer.send(Class::Lossless, Digits(1)).is_ok());
            assert!(producer.send(Class::Lossless, Digits(2)).is_ok());
            producer.close();
        });
        let mut got = Vec::new();
        while let Some(Digits(n)) = queue.recv() {
            got.push(n);
        }
        assert!(sender.join().is_ok());
        assert_eq!(got, [1, 2]);
    }

    /// Closing wakes a producer that is waiting for room, and hands its
    /// item back; what was queued can still be received.
    pub fn closing_wakes_a_waiting_producer_and_keeps_what_was_queued() {
        let queue = Queue::new(1);
        assert!(queue.send(Class::Lossless, Digits(1)).is_ok());
        let producer = queue.clone();
        let sender = thread::spawn(move || producer.send(Class::Lossless, Digits(2)).is_err());
        queue.close();
        let handed_back = sender.join().unwrap_or(false);
        let first = queue.recv().map(|d| d.0);
        // The second send either lost the race (and was queued before the
        // close, which cannot be: the queue was full) or was handed back.
        assert!(handed_back);
        assert_eq!(first, Some(1));
        assert!(queue.recv().is_none());
    }

    /// One producer of one stream and a consumer that runs meanwhile: the
    /// digits arrive in the order they were sent, merged or not.
    pub fn a_stream_keeps_its_order_while_the_consumer_runs() {
        let queue = Queue::new(1);
        let producer = queue.clone();
        let sender = thread::spawn(move || {
            assert!(producer.send(Class::Stream(1), Digits(1)).is_ok());
            assert!(producer.send(Class::Stream(1), Digits(2)).is_ok());
            producer.close();
        });
        let mut digits = String::new();
        while let Some(Digits(n)) = queue.recv() {
            digits.push_str(&n.to_string());
        }
        assert!(sender.join().is_ok());
        assert_eq!(digits, "12");
    }

    /// A poll that may time out races a push: the item comes exactly once,
    /// whether the poll saw it or timed out first and then waited. A push
    /// whose wake is missed leaves the wait stuck, which loom reports as a
    /// deadlock. (loom does not model the clock, so a timed wait there is a
    /// plain wait and the zero limit is the timeout.)
    pub fn a_timeout_racing_a_push_loses_nothing_and_misses_no_wake() {
        let queue = Queue::new(1);
        let producer = queue.clone();
        let sender = thread::spawn(move || {
            assert!(producer.send(Class::Lossless, Digits(7)).is_ok());
        });
        // Nothing closes the queue, so only the push's own wake can end
        // the wait.
        let got = match queue.recv_timeout(Duration::ZERO) {
            Taken::Timeout => queue.recv_timeout(Duration::from_secs(60)),
            taken => taken,
        };
        assert!(sender.join().is_ok());
        assert_eq!(got, Taken::Item(Digits(7)));
    }

    /// Two sources put an item each and then nudge; the taker takes a nudge
    /// first and then looks at the items. However they fall, a taker that
    /// saw too few is nudged again: one that sleeps with an item waiting is
    /// a deadlock to loom.
    pub fn a_nudge_after_an_item_leaves_none_unseen() {
        let queue = Queue::new(1);
        let items = Arc::new(Mutex::new(0));
        let sources: Vec<_> = (0..2)
            .map(|_| {
                let (queue, items) = (queue.clone(), items.clone());
                thread::spawn(move || {
                    if let Ok(mut items) = items.lock() {
                        *items += 1;
                    }
                    queue.nudge(0, Digits(0));
                })
            })
            .collect();
        let mut seen = 0;
        while seen < 2 {
            assert!(queue.recv().is_some());
            seen = items.lock().map_or(2, |items| *items);
        }
        for source in sources {
            assert!(source.join().is_ok());
        }
    }
}

#[cfg(all(test, not(loom)))]
mod tests {
    use super::scenarios::*;

    #[test]
    fn a_full_queue_makes_the_producer_wait_and_loses_nothing_on_real_threads() {
        a_full_queue_makes_the_producer_wait_and_loses_nothing();
    }

    #[test]
    fn closing_wakes_a_waiting_producer_and_keeps_what_was_queued_on_real_threads() {
        closing_wakes_a_waiting_producer_and_keeps_what_was_queued();
    }

    #[test]
    fn a_stream_keeps_its_order_while_the_consumer_runs_on_real_threads() {
        a_stream_keeps_its_order_while_the_consumer_runs();
    }

    #[test]
    fn a_nudge_after_an_item_leaves_none_unseen_on_real_threads() {
        a_nudge_after_an_item_leaves_none_unseen();
    }

    #[test]
    fn a_timeout_racing_a_push_loses_nothing_and_misses_no_wake_on_real_threads() {
        a_timeout_racing_a_push_loses_nothing_and_misses_no_wake();
    }
}

/// Run under `--cfg loom`: every interleaving of the scenarios.
#[cfg(all(test, loom))]
mod interleavings {
    use super::scenarios::*;

    #[test]
    fn a_nudge_after_an_item_leaves_none_unseen_in_every_interleaving() {
        loom::model(a_nudge_after_an_item_leaves_none_unseen);
    }

    #[test]
    fn a_full_queue_makes_the_producer_wait_and_loses_nothing_in_every_interleaving() {
        loom::model(a_full_queue_makes_the_producer_wait_and_loses_nothing);
    }

    #[test]
    fn closing_wakes_a_waiting_producer_and_keeps_what_was_queued_in_every_interleaving() {
        loom::model(closing_wakes_a_waiting_producer_and_keeps_what_was_queued);
    }

    #[test]
    fn a_stream_keeps_its_order_while_the_consumer_runs_in_every_interleaving() {
        loom::model(a_stream_keeps_its_order_while_the_consumer_runs);
    }

    #[test]
    fn a_timeout_racing_a_push_loses_nothing_and_misses_no_wake_in_every_interleaving() {
        loom::model(a_timeout_racing_a_push_loses_nothing_and_misses_no_wake);
    }
}
