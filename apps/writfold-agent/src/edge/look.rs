//! The reader thread's wake and terminal-event stamping (#1796, `HarnessStamp`).
//!
//! This is the only state shared between the reader thread and the owner
//! besides the queue: a wake when a question comes or a frame gives the
//! keyboard, the Enter guard's end so the reader knows when it may rest with
//! no timer, and the park while the terminal is lent to an editor.
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, poll, read};
use signal_hook::consts::{SIGCONT, SIGWINCH};
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// Short look probe: checks buffered library events and the terminal fd.
const LOOK: Duration = Duration::from_millis(1);
/// Reader turn while a box is standing or its Enter guard is active.
const NEAR: Duration = Duration::from_millis(20);
/// Reader turn while the terminal may be lent to an editor or a guard runs.
const TURN: Duration = Duration::from_millis(100);
/// Two looks farther apart than this while looking in turns count as a
/// program standstill (stopped or starved of CPU).
const STILL: Duration = Duration::from_millis(500);

/// What the reader thread sends to the owner through the single queue.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RawEvent {
    /// A terminal event, stamped with the earliest ms it can have arrived
    /// (`came_ms`, from the last empty look) and the ms it was read (`read_ms`).
    Event {
        event: Event,
        came_ms: u64,
        read_ms: u64,
    },
    /// The program stood still while looking in turns; sent before any key
    /// read after it.
    Standstill { now_ms: u64 },
    /// The terminal was returned from an editor or `SIGCONT`; sent after an
    /// empty look and before any key read after it.
    Returned { now_ms: u64 },
}

/// When the reader last found nothing to read (local to the reader thread).
#[derive(Debug)]
pub(super) struct Looked {
    empty: Instant,
    last_turn: Option<Instant>,
    /// True immediately after an `Event::Paste` while buffered events are
    /// still waiting with zero delay (#1468).
    after_paste: bool,
}

impl Default for Looked {
    fn default() -> Self {
        Looked {
            empty: Instant::now(),
            last_turn: None,
            after_paste: false,
        }
    }
}

impl Looked {
    pub fn nothing(&mut self, at: Instant) {
        self.empty = at;
    }

    pub fn from(&self, at: Instant) -> Instant {
        self.empty.min(at)
    }
}

/// Shared wake/park handle between the owner and the reader thread (~55 lines).
#[derive(Debug)]
pub struct ReaderWake {
    origin: Instant,
    asleep: AtomicBool,
    active: AtomicBool,
    guard_until: AtomicU64,
    sent: AtomicBool,
    size: AtomicU64,
    editable: AtomicBool,
    lent: AtomicBool,
    parked: AtomicBool,
    continued: Arc<AtomicBool>,
}

impl Default for ReaderWake {
    fn default() -> Self {
        Self::new()
    }
}

fn packed(columns: u16, rows: u16) -> u64 {
    (u64::from(columns) << 32) | u64::from(rows)
}

impl ReaderWake {
    pub fn new() -> Self {
        Self::from_origin(Instant::now())
    }

    pub fn from_origin(origin: Instant) -> Self {
        let continued = Arc::new(AtomicBool::new(false));
        let _ = signal_hook::flag::register(SIGCONT, Arc::clone(&continued));
        ReaderWake {
            origin,
            asleep: AtomicBool::new(false),
            active: AtomicBool::new(false),
            guard_until: AtomicU64::new(0),
            sent: AtomicBool::new(false),
            size: AtomicU64::new(0),
            editable: AtomicBool::new(false),
            lent: AtomicBool::new(false),
            parked: AtomicBool::new(false),
            continued,
        }
    }

    /// Monotonic session origin shared by the reader and owner clock.
    pub fn origin(&self) -> Instant {
        self.origin
    }

    /// Convert an `Instant` into monotonic ms since `origin`.
    pub fn ms(&self, at: Instant) -> u64 {
        u64::try_from(at.saturating_duration_since(self.origin).as_millis()).unwrap_or(u64::MAX)
    }

    /// Current monotonic ms since `origin`.
    pub fn now_ms(&self) -> u64 {
        self.ms(Instant::now())
    }

    pub(super) fn begins_at(&self, (columns, rows): (u16, u16)) {
        self.size.store(packed(columns, rows), Ordering::SeqCst);
    }

    /// Tell the reader whether a question stands and when the Enter guard ends.
    pub fn sync_box(&self, active: bool, guard_until: Option<u64>) {
        self.active.store(active, Ordering::SeqCst);
        self.guard_until
            .store(guard_until.unwrap_or(0), Ordering::SeqCst);
    }

    /// A question arrived or its first frame is on screen: wake a sleeping reader.
    pub fn wake_box(&self) {
        self.active.store(true, Ordering::SeqCst);
        if !self.is_lent() {
            self.rouse();
        }
    }

    /// A frame that gives the keyboard is on the terminal: wake so the reader
    /// takes a fresh empty look.
    pub fn gives(&self) {
        if !self.is_lent() {
            self.rouse();
        }
    }

    pub fn set_editable(&self, open: bool) {
        self.editable.store(open, Ordering::SeqCst);
    }

    pub fn is_lent(&self) -> bool {
        self.lent.load(Ordering::SeqCst)
    }

    pub fn take_terminal(&self) -> bool {
        self.lent.store(true, Ordering::SeqCst);
        self.rouse();
        for _ in 0..100 {
            if self.parked.load(Ordering::SeqCst) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        self.return_terminal();
        false
    }

    pub fn return_terminal(&self) {
        self.lent.store(false, Ordering::SeqCst);
    }

    pub(super) fn waits(&self) -> Option<bool> {
        let lent = self.lent.load(Ordering::SeqCst);
        self.parked.store(lent, Ordering::SeqCst);
        (lent || self.editable.load(Ordering::SeqCst)).then_some(lent)
    }

    fn turn(&self, at: Instant) -> Option<Duration> {
        if self.active.load(Ordering::SeqCst) {
            return Some(NEAR);
        }
        let guard = self.guard_until.load(Ordering::SeqCst);
        let guarded = guard > 0 && self.ms(at) < guard;
        (guarded || self.waits().is_some()).then_some(TURN)
    }

    fn rests(&self, at: Instant) -> Option<Duration> {
        self.asleep.store(true, Ordering::SeqCst);
        self.turn(at)
    }

    pub(super) fn rouse(&self) {
        if self.asleep.swap(false, Ordering::SeqCst) {
            self.sent.store(true, Ordering::SeqCst);
            if signal_hook::low_level::raise(SIGWINCH).is_err() {
                self.sent.store(false, Ordering::SeqCst);
            }
        }
    }

    pub(super) fn wakes_nobody(&self) {
        self.asleep.store(false, Ordering::SeqCst);
    }

    #[cfg(test)]
    pub fn rested(&self) {
        self.rests(Instant::now());
    }

    #[cfg(test)]
    pub fn resting(&self) -> bool {
        self.asleep.load(Ordering::SeqCst)
    }

    fn woken(&self, event: &Event) -> bool {
        let Event::Resize(columns, rows) = event else {
            return false;
        };
        let size = packed(*columns, *rows);
        let same = self.size.swap(size, Ordering::SeqCst) == size;
        same && self.sent.swap(false, Ordering::SeqCst)
    }

    /// Read the next stamped terminal event, standstill, or return notice.
    pub(super) fn next_event(&self, looked: &mut Looked) -> io::Result<RawEvent> {
        loop {
            if let Some(returned) = self.check_returned(looked)? {
                return Ok(returned);
            }
            let at = Instant::now();
            if looked
                .last_turn
                .is_some_and(|prev| at.saturating_duration_since(prev) > STILL)
            {
                looked.last_turn = None;
                return Ok(RawEvent::Standstill {
                    now_ms: self.ms(at),
                });
            }
            let burst_after_paste = poll_after_paste(looked)?;
            if !burst_after_paste && !poll(LOOK)? {
                looked.nothing(at);
                let turn = self.rests(at);
                looked.last_turn = turn.map(|_| at);
                if let Some(turn) = turn
                    && !poll(turn)?
                {
                    continue;
                }
            }
            let event = read();
            self.wakes_nobody();
            let event = rewrite_paste_enter(
                event.inspect_err(|_| looked.last_turn = None)?,
                looked,
                burst_after_paste,
            );
            if !self.woken(&event) {
                let read_at = Instant::now();
                let came = looked.from(read_at);
                return Ok(RawEvent::Event {
                    event,
                    came_ms: self.ms(came),
                    read_ms: self.ms(read_at),
                });
            }
        }
    }

    fn check_returned(&self, looked: &mut Looked) -> io::Result<Option<RawEvent>> {
        if self.waits() == Some(true) {
            while self.waits() == Some(true) {
                std::thread::sleep(Duration::from_millis(10));
            }
        } else if !self.continued.swap(false, Ordering::SeqCst) {
            return Ok(None);
        }
        let at = Instant::now();
        if !poll(LOOK)? {
            looked.nothing(at);
        }
        looked.last_turn = None;
        Ok(Some(RawEvent::Returned {
            now_ms: self.ms(at),
        }))
    }
}

fn poll_after_paste(looked: &mut Looked) -> io::Result<bool> {
    if !looked.after_paste {
        return Ok(false);
    }
    if poll(Duration::ZERO)? {
        Ok(true)
    } else {
        looked.after_paste = false;
        Ok(false)
    }
}

/// An `Enter` already buffered immediately after `Event::Paste` inserts a
/// newline and never submits the prompt (#1468).
fn rewrite_paste_enter(event: Event, looked: &mut Looked, burst_after_paste: bool) -> Event {
    if matches!(event, Event::Paste(_)) {
        looked.after_paste = true;
        return event;
    }
    if burst_after_paste
        && let Event::Key(key) = event
        && key.code == KeyCode::Enter
        && key.modifiers.is_empty()
    {
        return Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));
    }
    event
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_sleeps_at_rest_and_wakes_for_box_and_guard() {
        let wake = ReaderWake::new();
        assert!(wake.rests(Instant::now()).is_none());
        wake.wake_box();
        assert!(wake.sent.load(Ordering::SeqCst));
        assert_eq!(wake.rests(Instant::now()), Some(NEAR));
        wake.sync_box(false, Some(wake.now_ms().saturating_add(500)));
        assert_eq!(wake.rests(Instant::now()), Some(TURN));
        wake.sync_box(false, Some(0));
        assert!(wake.rests(Instant::now()).is_none());
    }

    #[test]
    fn window_resize_deduplicates_only_self_wake() {
        let wake = ReaderWake::new();
        wake.begins_at((100, 30));
        assert!(!wake.woken(&Event::Resize(100, 30)));
        wake.sent.store(true, Ordering::SeqCst);
        assert!(!wake.woken(&Event::Resize(90, 30)));
        assert!(wake.woken(&Event::Resize(90, 30)));
        assert!(!wake.woken(&Event::Resize(90, 30)));
    }
}
