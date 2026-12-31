//! Single-threaded UI flags and pure key-mapping helpers for the picker,
//! pager, and decision box (#530, #1796).
//!
//! Under one owner there are zero atomics and zero locks here: [`Local`] lives
//! solely on the owner thread alongside [`super::Reader`] and [`crate::present::Present`].
use super::Page;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use writfold_harness_view::{decide, declared::Declared, paths, picker::Key, words::Known};

/// Plain, single-threaded screen flags owned solely by the owner thread.
/// Zero atomics, zero mutexes (#1796).
#[derive(Debug, Default)]
pub struct Local {
    /// Whether agent/task rows are shown under the prompt.
    pub rows: bool,
    /// Whether the box in front is scrollable with the mouse wheel.
    pub long: bool,
    /// Whether the box's focus is on its typed row.
    pub typing: bool,
    /// Whether the rewind list is open.
    pub rewinding: bool,
    /// Login screen stage: 0 closed, 1 choosing, 2 key entry, 3 waiting.
    pub login: u8,
    /// Messages wait for the next request: Up takes them back (#872).
    pub waiting: bool,
    /// Full-screen mode is active: keys scroll it (#873).
    pub full: bool,
    /// Transcript text is selected: Ctrl+C copies it.
    pub picked: bool,
    /// An overlay screen (`/usage`, `/mode`, `/show-plan`) has the keys.
    pub screen: bool,
    /// Walked files from the names thread (`Said::Walked`).
    pub at_files: Arc<BTreeSet<String>>,
    /// Whether the latest file walk finished without hitting its bound.
    pub at_complete: bool,
    /// Point lookups answered by the names thread (`Said::Looked`).
    pub at_looked: BTreeMap<String, Vec<String>>,
    /// Known skills for `/` words under the prompt.
    pub skills: Arc<Known>,
}

impl Local {
    pub fn tell_skills(&mut self, declared: Declared) {
        self.skills = Arc::new(Known::of(declared));
    }

    pub fn walked(&mut self, files: Arc<BTreeSet<String>>, complete: bool) {
        self.at_files = files;
        self.at_complete = complete;
    }

    pub fn looked(&mut self, name: String, files: Vec<String>) {
        self.at_looked.insert(name, files);
    }

    pub fn named(&self, letters: &str) -> (Vec<String>, bool) {
        (paths::named(&self.at_files, letters), self.at_complete)
    }

    pub fn found(&self, letters: &str) -> Option<Vec<String>> {
        self.at_looked.get(letters).cloned()
    }
}

/// Route a key while the pager (or its `/` search bar) holds focus (#1802).
pub(super) fn paging_key(
    paging: &mut bool,
    paging_search: &mut bool,
    key: &KeyEvent,
) -> Option<Page> {
    if *paging_search {
        return search_bar_key(paging, paging_search, key);
    }
    let moved = page(key);
    if moved == Some(Page::SearchStart) {
        *paging_search = true;
    }
    *paging = moved != Some(Page::Close);
    moved
}

fn search_bar_key(paging: &mut bool, paging_search: &mut bool, key: &KeyEvent) -> Option<Page> {
    if ctrl(key) == Some('o') {
        *paging = false;
        *paging_search = false;
        return Some(Page::Close);
    }
    match key.code {
        KeyCode::Esc => {
            *paging_search = false;
            Some(Page::SearchCancel)
        }
        KeyCode::Enter => {
            *paging_search = false;
            Some(Page::SearchEnter)
        }
        KeyCode::Backspace => Some(Page::SearchBackspace),
        KeyCode::Char(c)
            if !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
        {
            Some(Page::SearchChar(c))
        }
        _ => None,
    }
}

/// The pager's keys, which an opened agent's screen shares.
pub(super) fn page(key: &KeyEvent) -> Option<Page> {
    if ctrl(key) == Some('o') {
        return Some(Page::Close);
    }
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => Some(Page::Close),
        KeyCode::Up if alt => Some(Page::PrevPrompt),
        KeyCode::Down if alt => Some(Page::NextPrompt),
        KeyCode::Char('[') => Some(Page::PrevPrompt),
        KeyCode::Char(']') => Some(Page::NextPrompt),
        KeyCode::Up | KeyCode::Char('k') => Some(Page::Up),
        KeyCode::Down | KeyCode::Char('j') => Some(Page::Down),
        KeyCode::PageUp | KeyCode::Char('b') => Some(Page::Back),
        KeyCode::PageDown | KeyCode::Char(' ') => Some(Page::Forward),
        KeyCode::Home | KeyCode::Char('g') => Some(Page::Top),
        KeyCode::End | KeyCode::Char('G') => Some(Page::Bottom),
        KeyCode::Char('/') => Some(Page::SearchStart),
        KeyCode::Char('n') => Some(Page::NextMatch),
        KeyCode::Char('N') => Some(Page::PrevMatch),
        _ => None,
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

/// The answer to a stop that waits (#921): `y` stops, only `n` and Esc
/// (or Ctrl+C) keep, and Up/Down move and close the question in the list.
pub fn answer(key: &KeyEvent, list_mode: bool) -> Option<Key> {
    if ctrl(key) == Some('c') {
        return Some(Key::Other);
    }
    if ctrl(key).is_some() || key.modifiers.contains(KeyModifiers::ALT) {
        return None;
    }
    match key.code {
        KeyCode::Char('y') => Some(Key::Yes),
        KeyCode::Char('n') | KeyCode::Esc => Some(Key::Other),
        KeyCode::Up if list_mode => Some(Key::Up),
        KeyCode::Down if list_mode => Some(Key::Down),
        _ => None,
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
        KeyCode::Char(digit @ '1'..='9') if !typing => digit
            .to_digit(10)
            .and_then(|n| u8::try_from(n).ok())
            .map(Box::Digit),
        KeyCode::Char(letter) => Some(Box::Char(letter)),
        _ => None,
    }
}
