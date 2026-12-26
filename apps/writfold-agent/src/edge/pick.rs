//! Which keys the agent picker takes on the input thread (#530).
//!
//! The input thread knows where the next key goes without asking the loop:
//! it follows the picker's mode with the same transition function the
//! loop's reducer uses ([`picker::after`]). The loop says two things back,
//! through [`Shared`]: whether agent rows are shown (so `↓` on an empty
//! prompt enters the list), and that the picker closed on its own because
//! nothing is left to show.
use super::Page;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use writfold_harness_view::decide;
use writfold_harness_view::picker::Key;
use writfold_harness_view::picker::Mode;

/// The pager's keys, which an opened agent's screen shares.
pub(super) fn page(key: &KeyEvent) -> Option<Page> {
    if ctrl(key) == Some('o') {
        return Some(Page::Close);
    }
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => Some(Page::Close),
        KeyCode::Up | KeyCode::Char('k') => Some(Page::Up),
        KeyCode::Down | KeyCode::Char('j') => Some(Page::Down),
        KeyCode::PageUp | KeyCode::Char('b') => Some(Page::Back),
        KeyCode::PageDown | KeyCode::Char(' ') => Some(Page::Forward),
        KeyCode::Home | KeyCode::Char('g') => Some(Page::Top),
        KeyCode::End | KeyCode::Char('G') => Some(Page::Bottom),
        _ => None,
    }
}

/// What the loop tells the input thread about the picker.
#[derive(Debug, Default)]
pub struct Shared {
    rows: AtomicBool,
    closed: AtomicBool,
    /// The mode a click put the picker in, until the reader takes it.
    moved: AtomicU8,
    /// The picker refused `m` (the root, or no one): the reader leaves the
    /// mail line it began.
    mail_refused: AtomicBool,
    /// The decision box is open and armed: it has the keys (#551).
    boxed: AtomicBool,
    long: AtomicBool,
    /// The box's focus is on its typed row: letters are text there.
    typing: AtomicBool,
    /// The rewind list is open: it has the keys (#454).
    rewinding: AtomicBool,
    /// A key of the command list is with the loop, which may answer it by
    /// writing the prompt (#1500).
    pub(super) menu: AtomicBool,
    /// The login box has the keys: 0 closed, 1 choosing, 2 typing a hidden
    /// key, 3 waiting for a sign-in (RFC harness-login).
    login: AtomicU8,
    /// A screen gave way to a box (#1120): 1 keys, pastes and presses are
    /// dropped; 2 the box takes keys, and a paste that comes before any key
    /// is still dropped, for it began before the box; 0 neither.
    hush: AtomicU8,
    /// Something was dropped since the loop last asked.
    hushed: AtomicBool,
    /// The loop opened the pager (`/help`), until the reader takes it.
    paged: AtomicBool,
    /// Messages wait for the next request: Up takes them back (#872).
    waiting: AtomicBool,
    /// The session has the full screen: keys scroll it (#873).
    full: AtomicBool,
    /// Text of the transcript is selected: Ctrl+C copies it.
    picked: AtomicBool,
    /// The `/usage` screen is open: it has the keys (#961).
    screen: AtomicBool,
    /// A prompt the loop put in the editor, until the reader takes it.
    loaded: std::sync::Mutex<Option<String>>,
    /// What the file list and its names tell the input thread (#1043).
    pub at: super::at::Held,
    /// The skills a prompt can name (#1669).
    pub skills: super::skills::Held,
    /// A report's box is open: the reader looks in between keys whether the
    /// terminal is wanted for an editor (#890).
    editable: AtomicBool,
    /// The loop wants the terminal, and whether the reader has let go of it.
    lent: AtomicBool,
    parked: AtomicBool,
}

impl Shared {
    pub fn set_editable(&self, open: bool) {
        self.editable.store(open, Ordering::SeqCst);
    }

    /// The reader's turn between two keys: whether it may block for the next
    /// one (`None`), must look in again soon (`Some(false)`), or has let go
    /// of the terminal (`Some(true)`).
    pub fn waits(&self) -> Option<bool> {
        let lent = self.lent.load(Ordering::SeqCst);
        self.parked.store(lent, Ordering::SeqCst);
        (lent || self.editable.load(Ordering::SeqCst)).then_some(lent)
    }

    /// The terminal's next event. While a report's box is open it waits in
    /// short turns, so that an editor can have the terminal.
    pub(super) fn next_event(&self) -> std::io::Result<crossterm::event::Event> {
        use crossterm::event::{poll, read};
        use std::time::Duration;
        loop {
            match self.waits() {
                None => return read(),
                Some(true) => std::thread::sleep(Duration::from_millis(10)),
                Some(false) => {
                    if poll(Duration::from_millis(50))? {
                        return read();
                    }
                }
            }
        }
    }

    /// Take the terminal from the reader; false when it did not let go.
    pub fn take_terminal(&self) -> bool {
        self.lent.store(true, Ordering::SeqCst);
        for _ in 0..100 {
            if self.parked.load(Ordering::SeqCst) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        self.return_terminal();
        false
    }

    pub fn return_terminal(&self) {
        self.lent.store(false, Ordering::SeqCst);
    }

    /// The box's command is longer than its window, or not.
    pub fn set_long(&self, long: bool) {
        self.long.store(long, Ordering::Relaxed);
    }

    /// Whether the wheel is the box's command's.
    pub fn long(&self) -> bool {
        self.long.load(Ordering::Relaxed) && self.boxed()
    }

    /// The decision box has the keys, or not; and whether it is typing.
    pub fn set_box(&self, keys: bool, typing: bool) {
        self.boxed.store(keys, Ordering::Relaxed);
        self.typing.store(typing, Ordering::Relaxed);
    }

    /// The `/usage` screen has the keys, or not.
    pub fn set_screen(&self, open: bool) {
        self.screen.store(open, Ordering::Relaxed);
    }

    pub fn screen(&self) -> bool {
        self.screen.load(Ordering::Relaxed)
    }

    pub fn set_full(&self, on: bool) {
        self.full.store(on, Ordering::Relaxed);
    }

    pub fn full(&self) -> bool {
        self.full.load(Ordering::Relaxed)
    }

    pub fn set_picked(&self, some: bool) {
        self.picked.store(some, Ordering::Relaxed);
    }

    pub fn picked(&self) -> bool {
        self.picked.load(Ordering::Relaxed)
    }

    pub fn set_waiting(&self, some: bool) {
        self.waiting.store(some, Ordering::Relaxed);
    }

    pub fn waiting(&self) -> bool {
        self.waiting.load(Ordering::Relaxed)
    }

    /// The rewind list has the keys, or not.
    pub fn set_rewinding(&self, open: bool) {
        self.rewinding.store(open, Ordering::Relaxed);
    }

    /// Drop what is typed until the box takes keys.
    pub fn hush(&self) {
        self.hush.store(1, Ordering::SeqCst);
    }

    /// The box takes keys, or there is none.
    pub fn unhush(&self) {
        // Only from 1: with no screen given way there is nothing to end.
        let order = (Ordering::SeqCst, Ordering::SeqCst);
        if self.hush.compare_exchange(1, 2, order.0, order.1).is_err() {}
    }

    pub fn hush_stage(&self) -> u8 {
        self.hush.load(Ordering::SeqCst)
    }

    pub fn end_hush(&self) {
        self.hush.store(0, Ordering::SeqCst);
    }

    pub fn note_hushed(&self) {
        self.hushed.store(true, Ordering::SeqCst);
    }

    pub fn take_hushed(&self) -> bool {
        self.hushed.swap(false, Ordering::SeqCst)
    }

    /// Which stage the login screen is in, or 0 when it is closed.
    pub fn set_login(&self, stage: u8) {
        self.login.store(stage, Ordering::Relaxed);
    }

    pub fn login(&self) -> u8 {
        self.login.load(Ordering::Relaxed)
    }

    pub fn rewinding(&self) -> bool {
        self.rewinding.load(Ordering::Relaxed)
    }

    /// The loop opened the pager: the next key is its.
    pub fn paged(&self) {
        self.paged.store(true, Ordering::Relaxed);
    }

    pub fn take_paged(&self) -> bool {
        self.paged.swap(false, Ordering::Relaxed)
    }

    /// Put `text` in the editor: the reader takes it before its next key.
    pub fn load(&self, text: String) {
        if let Ok(mut slot) = self.loaded.lock() {
            *slot = Some(text);
        }
    }

    pub fn take_loaded(&self) -> Option<String> {
        self.loaded.lock().ok().and_then(|mut slot| slot.take())
    }

    pub fn boxed(&self) -> bool {
        self.boxed.load(Ordering::Relaxed)
    }

    pub fn typing(&self) -> bool {
        self.typing.load(Ordering::Relaxed)
    }

    /// Whether agent rows are shown now.
    pub fn set_rows(&self, shown: bool) {
        self.rows.store(shown, Ordering::Relaxed);
    }

    pub fn rows(&self) -> bool {
        self.rows.load(Ordering::Relaxed)
    }

    /// The picker closed on its own.
    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
    }

    /// A click moved the picker to `mode`: the reader follows it.
    pub fn moved(&self, mode: Mode) {
        let code = match mode {
            Mode::Off => 1,
            Mode::List => 2,
            Mode::Open => 3,
        };
        self.moved.store(code, Ordering::Relaxed);
    }

    /// The mode a click moved the picker to since this was last asked.
    pub fn take_moved(&self) -> Option<Mode> {
        match self.moved.swap(0, Ordering::Relaxed) {
            1 => Some(Mode::Off),
            2 => Some(Mode::List),
            3 => Some(Mode::Open),
            _ => None,
        }
    }

    pub fn refuse_mail(&self) {
        self.mail_refused.store(true, Ordering::Relaxed);
    }

    pub fn take_mail_refused(&self) -> bool {
        self.mail_refused.swap(false, Ordering::Relaxed)
    }

    /// Whether the picker closed on its own since this was last asked.
    pub fn take_closed(&self) -> bool {
        self.closed.swap(false, Ordering::Relaxed)
    }
}

fn ctrl(key: &KeyEvent) -> Option<char> {
    match key.code {
        KeyCode::Char(letter) if key.modifiers.contains(KeyModifiers::CONTROL) => Some(letter),
        _ => None,
    }
}

/// A key in the agent list. Anything else is ignored there.
pub fn list(key: &KeyEvent) -> Option<Key> {
    if ctrl(key).is_some_and(|letter| letter == 'c') {
        return Some(Key::Esc);
    }
    if ctrl(key).is_some_and(|letter| letter == 't') {
        return Some(Key::Jump);
    }
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => Some(Key::Up),
        KeyCode::Down | KeyCode::Char('j') => Some(Key::Down),
        KeyCode::Enter => Some(Key::Enter),
        KeyCode::Esc | KeyCode::Char('q') => Some(Key::Esc),
        KeyCode::Char('x') => Some(Key::Stop),
        KeyCode::Char('m') => Some(Key::Mail),
        _ => None,
    }
}

/// The answer to a stop that waits: `y` stops, any other key keeps.
pub fn answer(key: &KeyEvent) -> Key {
    if ctrl(key).is_none() && key.code == KeyCode::Char('y') {
        Key::Yes
    } else {
        Key::Other
    }
}

/// A key in an opened agent view that is the picker's; scrolling keys are
/// the pager's.
pub fn open(key: &KeyEvent) -> Option<Key> {
    match (ctrl(key), key.code) {
        (None, KeyCode::Char('x')) => Some(Key::Stop),
        (None, KeyCode::Char('m')) => Some(Key::Mail),
        (Some('c'), _) | (None, KeyCode::Esc | KeyCode::Char('q')) => Some(Key::Esc),
        (None, KeyCode::Tab) => Some(Key::Tab),
        (Some('t'), _) => Some(Key::Jump),
        _ => None,
    }
}

/// A key while the decision box has the keys. On its typed row letters,
/// digits and brackets are text; elsewhere they are the box's keys.
pub fn decide(key: &KeyEvent, typing: bool) -> Option<decide::Key> {
    use decide::Key as Box;
    if ctrl(key).is_some_and(|letter| letter == 'c') {
        return Some(Box::Esc);
    }
    match key.code {
        KeyCode::Esc => Some(Box::Esc),
        KeyCode::Enter => Some(Box::Enter),
        KeyCode::Up => Some(Box::Up),
        KeyCode::Down => Some(Box::Down),
        KeyCode::PageUp => Some(Box::PageUp),
        KeyCode::PageDown => Some(Box::PageDown),
        KeyCode::Left => Some(Box::Left),
        KeyCode::Right => Some(Box::Right),
        KeyCode::Tab => Some(Box::Next),
        KeyCode::BackTab => Some(Box::Prev),
        KeyCode::Backspace => Some(Box::Backspace),
        // What a letter means is the box's to say: it knows whether words
        // are being typed. `typing` may be a frame behind.
        KeyCode::Char(digit @ '1'..='9') if !typing => digit
            .to_digit(10)
            .and_then(|n| u8::try_from(n).ok())
            .map(Box::Digit),
        KeyCode::Char(letter) => Some(Box::Char(letter)),
        _ => None,
    }
}
