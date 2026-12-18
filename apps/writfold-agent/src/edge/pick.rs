//! Which keys the agent picker takes on the input thread (#530).
//!
//! The input thread knows where the next key goes without asking the loop:
//! it follows the picker's mode with the same transition function the
//! loop's reducer uses ([`picker::after`]). The loop says two things back,
//! through [`Shared`]: whether agent rows are shown (so `↓` on an empty
//! prompt enters the list), and that the picker closed on its own because
//! nothing is left to show.
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::sync::atomic::{AtomicBool, Ordering};
use writfold_harness_view::picker::Key;

/// What the loop tells the input thread about the picker.
#[derive(Debug, Default)]
pub struct Shared {
    rows: AtomicBool,
    closed: AtomicBool,
}

impl Shared {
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
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => Some(Key::Up),
        KeyCode::Down | KeyCode::Char('j') => Some(Key::Down),
        KeyCode::Enter => Some(Key::Enter),
        KeyCode::Esc | KeyCode::Char('q') => Some(Key::Esc),
        KeyCode::Char('x') => Some(Key::Stop),
        _ => None,
    }
}

/// A key in an opened agent view that is the picker's; scrolling keys are
/// the pager's.
pub fn open(key: &KeyEvent) -> Option<Key> {
    match (ctrl(key), key.code) {
        (Some('x'), _) => Some(Key::Stop),
        (Some('c'), _) | (None, KeyCode::Esc | KeyCode::Char('q')) => Some(Key::Esc),
        (None, KeyCode::Tab) => Some(Key::Tab),
        _ => None,
    }
}
