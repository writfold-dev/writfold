//! How the input thread waits for a key. A key's own time is not known, only
//! that it was pressed no earlier than the reader last found nothing to read
//! ([`Looked`]). So while a box stands the reader looks in short turns, and
//! with none it sleeps in one read, with no timer, until a key comes.
//!
//! The first frame of a box wakes a sleeping reader. Nothing rests on that: a
//! key that a sleeping read brings is as old as the sleep, so a reader that
//! was not woken only makes the box refuse a key.
use super::{board::Looked, pick::Shared};
use crossterm::event::{Event, poll, read};
use std::{
    io,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, Instant},
};

/// Long enough that the terminal is looked at: with no time at all the
/// library answers from what it has already read.
const LOOK: Duration = Duration::from_millis(1);
/// One turn, while a box may take the next key and while it only stands.
const NEAR: Duration = Duration::from_millis(20);
const TURN: Duration = Duration::from_millis(100);

/// What the loop and a sleeping reader know of each other.
#[derive(Debug, Default)]
pub(super) struct Wakes {
    /// The reader waits longer than one short turn, or is about to: in a read
    /// with no timer, or in a long turn.
    asleep: AtomicBool,
    /// A box is about to be shown.
    pub due: AtomicBool,
    /// The loop has woken the reader, and its event has not come yet.
    sent: AtomicBool,
    /// The columns and rows of the last frame.
    size: AtomicU64,
}

fn packed((columns, rows): (usize, usize)) -> u64 {
    let half = |cells: usize| u64::from(u32::try_from(cells).unwrap_or(u32::MAX));
    (half(columns) << 32) | half(rows)
}

impl Shared {
    /// The size the frames are painted for.
    pub fn painted_for(&self, columns: usize, rows: usize) {
        let size = packed((columns, rows));
        self.wakes.size.store(size, Ordering::SeqCst);
    }

    /// How long the next turn is; none to sleep until a key comes.
    fn turn(&self) -> Option<Duration> {
        if self.wakes.due.load(Ordering::SeqCst) || self.soon() {
            return Some(NEAR);
        }
        (self.stood() || self.waits().is_some()).then_some(TURN)
    }

    /// How long the reader rests now. It says that it does first and looks
    /// again after, and the loop says that a box is due before it asks who
    /// rests: one of the two sees the other.
    fn rests(&self) -> Option<Duration> {
        self.wakes.asleep.store(true, Ordering::SeqCst);
        let turn = self.turn();
        let long = turn != Some(NEAR);
        self.wakes.asleep.store(long, Ordering::SeqCst);
        turn
    }

    /// Another box is about to be shown: a reader that rests is woken, by the
    /// signal that a changed window sends. It goes to this process alone.
    pub(super) fn wake(&self) {
        self.wakes.due.store(true, Ordering::SeqCst);
        let lent = self.is_lent();
        if self.wakes.asleep.swap(false, Ordering::SeqCst) && !lent {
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
    /// told, for the frame on the screen is of another size.
    fn woken(&self, event: &Event) -> bool {
        let Event::Resize(columns, rows) = event else {
            return false;
        };
        let size = (crate::terminal::fit(*columns), usize::from(*rows));
        self.wakes.sent.swap(false, Ordering::SeqCst)
            && self.wakes.size.load(Ordering::SeqCst) == packed(size)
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
                if let Some(turn) = self.rests()
                    && !poll(turn)?
                {
                    continue;
                }
            }
            let event = read();
            self.wakes_nobody();
            let event = event?;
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

    fn asleep(shared: &Shared) -> bool {
        shared.wakes.asleep.load(Ordering::SeqCst)
    }

    fn sent(shared: &Shared) -> bool {
        shared.wakes.sent.load(Ordering::SeqCst)
    }

    #[test]
    fn a_reader_sleeps_only_with_no_box_and_the_first_frame_of_one_wakes_it() {
        let shared = Shared::default();
        shared.clock(0);
        assert!(shared.rests().is_none() && !sent(&shared));
        shared.stands(Some(A), None);
        assert!(sent(&shared) && !asleep(&shared), "it is woken");
        assert_eq!(shared.rests(), Some(NEAR), "its second runs");
        // It only stands, for the prompt holds a draft: a long turn, which
        // its next frames do not end.
        shared.board_at(Instant::now(), |keys, _| keys.prompt(true, false));
        assert_eq!(shared.rests(), Some(TURN));
        shared.wakes.sent.store(false, Ordering::SeqCst);
        shared.stands(Some(A), None);
        assert!(!sent(&shared) && asleep(&shared));
        // The next question does.
        shared.stands(Some(Front { nth: 1, turn: 1 }), None);
        assert!(sent(&shared));
        // Gone, unanswered: it sleeps again.
        shared.stands(None, None);
        assert!(shared.rests().is_none());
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
        assert_eq!(shared.rests(), Some(TURN));
        shared.rebase(8_001, Instant::now());
        assert!(shared.rests().is_none());
    }

    /// It is about to sleep as the box comes: one of them sees the other.
    #[test]
    fn a_box_that_is_due_keeps_the_reader_awake() {
        let shared = Shared::default();
        shared.wake();
        assert!(shared.rests() == Some(NEAR) && !sent(&shared));
    }

    #[test]
    fn nobody_is_woken_while_the_terminal_is_lent_or_given_back() {
        let shared = Shared::default();
        assert!(shared.rests().is_none());
        shared.wakes_nobody();
        shared.stands(Some(A), None);
        assert!(!sent(&shared), "given back");
        let shared = Shared::default();
        assert!(shared.rests().is_none());
        shared.lend();
        shared.stands(Some(A), None);
        assert!(!sent(&shared), "lent");
    }

    #[test]
    fn a_window_that_changed_at_the_same_moment_is_told() {
        let shared = Shared::default();
        shared.painted_for(crate::terminal::fit(100), 30);
        let size = |columns, rows| Event::Resize(columns, rows);
        assert!(!shared.woken(&size(100, 30)), "nobody was woken");
        for (event, own) in [(size(100, 30), true), (size(90, 30), false)] {
            shared.wakes.sent.store(true, Ordering::SeqCst);
            assert_eq!(shared.woken(&event), own, "{event:?}");
            assert!(!shared.woken(&event), "one event for one wake");
        }
    }
}
