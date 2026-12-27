//! How the input thread waits for a key. A key's own time is not known, only
//! that it was pressed no earlier than the reader last found nothing to read
//! ([`Looked`]). So while a box stands the reader looks in short turns, and
//! with none it sleeps in one read, with no timer, until a key comes.
//!
//! The first frame of a box wakes the reader, and so does the frame that gives
//! it the keyboard: a look between the two frames and the key that follows
//! shows that the key is new. Nothing rests on that: a key that a sleeping
//! read brings is as old as the sleep, so a reader that was not woken only
//! makes the box refuse a key.
use super::{board::Looked, pick::Shared};
use crossterm::event::{Event, poll, read};
use std::{
    io,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, Instant},
};

/// Long enough that the terminal is looked at: with no time at all the
/// library answers from what it has already read. The limit of it: a thread
/// held up for this long between two lines of the library gets the answer
/// "nothing" with no look, and a key that lay ready then counts as new. What
/// the library has read and not given out yet cannot be asked for otherwise.
const LOOK: Duration = Duration::from_millis(1);
/// One turn while a box's second runs, and while it stands with the keyboard
/// or without: a look after it took the keyboard is enough then.
const NEAR: Duration = Duration::from_millis(20);
const TURN: Duration = Duration::from_millis(100);

/// What the loop and a sleeping reader know of each other.
#[derive(Debug, Default)]
pub(super) struct Wakes {
    /// The reader rests, or is about to: in a read with no timer or in a turn.
    asleep: AtomicBool,
    /// A box is about to be shown.
    pub due: AtomicBool,
    /// The loop has woken the reader, and its event has not come yet.
    sent: AtomicBool,
    /// The columns and rows the loop was last told of.
    size: AtomicU64,
}

fn packed(columns: u16, rows: u16) -> u64 {
    (u64::from(columns) << 32) | u64::from(rows)
}

impl Shared {
    /// The size the terminal has as the reader begins.
    pub(super) fn begins_at(&self, (columns, rows): (u16, u16)) {
        self.wakes
            .size
            .store(packed(columns, rows), Ordering::SeqCst);
    }

    /// How long the next turn is after a look at `at` that found nothing; none
    /// to sleep until a key comes. What the sleep brings is as old as that
    /// look, so it has to be one after the last Enter could be for a box.
    fn turn(&self, at: Instant) -> Option<Duration> {
        if self.wakes.due.load(Ordering::SeqCst) || self.soon() {
            return Some(NEAR);
        }
        (self.stood(at) || self.waits().is_some()).then_some(TURN)
    }

    /// How long the reader rests now. It says that it does first and looks
    /// again after, and the loop says that a box is due before it asks who
    /// rests: one of the two sees the other.
    fn rests(&self, at: Instant) -> Option<Duration> {
        self.wakes.asleep.store(true, Ordering::SeqCst);
        self.turn(at)
    }

    /// Another box is about to be shown: a reader that rests is woken, by the
    /// signal that a changed window sends. It goes to this process alone.
    pub(super) fn wake(&self) {
        self.wakes.due.store(true, Ordering::SeqCst);
        if !self.is_lent() {
            self.rouse();
        }
    }

    /// The next frame says that the box has the keyboard: the reader looks
    /// now, so that a key pressed on seeing the frame is not older than it.
    pub fn gives(&self) {
        if !self.is_lent() {
            self.rouse();
        }
    }

    /// End the reader's rest.
    pub(super) fn rouse(&self) {
        if self.wakes.asleep.swap(false, Ordering::SeqCst) {
            self.wakes.sent.store(true, Ordering::SeqCst);
            if signal_hook::low_level::raise(signal_hook::consts::SIGWINCH).is_err() {
                self.wakes.sent.store(false, Ordering::SeqCst);
            }
        }
    }

    /// The reader is gone, or the terminal is: nobody is to be woken.
    pub(super) fn wakes_nobody(&self) {
        self.wakes.asleep.store(false, Ordering::SeqCst);
    }

    /// Whether `event` is the loop's own wake. A window that did change is
    /// told, whatever size the loop has read for itself by now.
    fn woken(&self, event: &Event) -> bool {
        let Event::Resize(columns, rows) = event else {
            return false;
        };
        let size = packed(*columns, *rows);
        let same = self.wakes.size.swap(size, Ordering::SeqCst) == size;
        same && self.wakes.sent.swap(false, Ordering::SeqCst)
    }

    /// The reader rests, as [`Shared::next_event`] would have it.
    #[cfg(test)]
    pub fn rested(&self) {
        self.rests(Instant::now());
    }

    #[cfg(test)]
    pub fn resting(&self) -> bool {
        self.wakes.asleep.load(Ordering::SeqCst)
    }

    /// The terminal's next event.
    pub(super) fn next_event(&self, looked: &mut Looked) -> io::Result<Event> {
        loop {
            if self.waits() == Some(true) {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            let at = Instant::now();
            if !poll(LOOK)? {
                looked.nothing(at);
                let turn = self.rests(at);
                self.looks(turn.map(|_| at));
                if let Some(turn) = turn
                    && !poll(turn)?
                {
                    continue;
                }
            }
            let event = read();
            self.wakes_nobody();
            let event = event.inspect_err(|_| self.looks(None))?;
            if !self.woken(&event) {
                return Ok(event);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use writfold_harness_view::keyboard::{Front, Goes, Press};

    const A: Front = Front { nth: 1, turn: 0 };

    fn sent(shared: &Shared) -> bool {
        shared.wakes.sent.load(Ordering::SeqCst)
    }

    #[test]
    fn a_reader_sleeps_only_with_no_box_and_the_first_frame_of_one_wakes_it() {
        let shared = Shared::default();
        shared.clock(0);
        assert!(shared.rests(Instant::now()).is_none() && !sent(&shared));
        shared.stands(Some(A), None);
        assert!(sent(&shared) && !shared.resting(), "it is woken");
        assert_eq!(shared.rests(Instant::now()), Some(NEAR), "its second runs");
        // The frame that gives it the keyboard: one more look, then long turns.
        shared.wakes.sent.store(false, Ordering::SeqCst);
        shared.gives();
        assert!(sent(&shared) && !shared.resting(), "it looks");
        // It only stands, for the prompt holds a draft: a long turn, which
        // its next frames do not end.
        shared.board_at(Instant::now(), |keys, _| keys.prompt(true, false));
        assert_eq!(shared.rests(Instant::now()), Some(TURN));
        shared.wakes.sent.store(false, Ordering::SeqCst);
        shared.stands(Some(A), None);
        assert!(!sent(&shared) && shared.resting());
        // The next question does.
        shared.stands(Some(Front { nth: 1, turn: 1 }), None);
        assert!(sent(&shared));
        // Gone, unanswered: it sleeps again.
        shared.stands(None, None);
        assert!(shared.rests(Instant::now()).is_none());
    }

    /// An Enter in the second after an answer may be meant for the box: the
    /// reader looks on for that long, and then sleeps.
    #[test]
    fn it_sleeps_again_once_the_answered_box_is_a_second_gone() {
        let shared = Shared::default();
        let began = Instant::now();
        shared.rebase(5_000, began);
        shared.stands(Some(A), None);
        let answer = Press {
            from: 7_000,
            to: 7_000,
            ..Press::default()
        };
        let went = shared.board_at(began, |keys, _| keys.press(answer));
        assert_eq!(went, Goes::Box(A));
        shared.stands(None, None);
        shared.rebase(7_500, Instant::now());
        assert_eq!(shared.rests(Instant::now()), Some(TURN));
        // The look came just before the end of that second, and it is over now:
        // one more look, else an Enter a minute later is as old as this one.
        let now = Instant::now();
        shared.rebase(8_001, now);
        let before = now.checked_sub(Duration::from_millis(5)).unwrap_or(now);
        assert_eq!(shared.rests(before), Some(TURN));
        assert!(shared.rests(now).is_none());
    }

    /// It is about to sleep as the box comes: one of them sees the other.
    #[test]
    fn a_box_that_is_due_keeps_the_reader_awake() {
        let shared = Shared::default();
        shared.wake();
        assert!(shared.rests(Instant::now()) == Some(NEAR) && !sent(&shared));
    }

    #[test]
    fn nobody_is_woken_while_the_terminal_is_lent_or_given_back() {
        let shared = Shared::default();
        assert!(shared.rests(Instant::now()).is_none());
        shared.wakes_nobody();
        shared.stands(Some(A), None);
        assert!(!sent(&shared), "given back");
        let shared = Shared::default();
        assert!(shared.rests(Instant::now()).is_none());
        shared.lend();
        shared.stands(Some(A), None);
        assert!(!sent(&shared), "lent");
    }

    /// Whatever the loop has read of the size by then, and in either order of
    /// the two events.
    #[test]
    fn a_window_that_changed_at_the_same_moment_is_told() {
        let shared = Shared::default();
        shared.begins_at((100, 30));
        let size = |columns, rows| Event::Resize(columns, rows);
        assert!(!shared.woken(&size(100, 30)), "nobody was woken");
        shared.wakes.sent.store(true, Ordering::SeqCst);
        assert!(!shared.woken(&size(90, 30)), "the window changed");
        assert!(shared.woken(&size(90, 30)), "and this is the wake");
        assert!(!shared.woken(&size(90, 30)), "one event for one wake");
    }
}
