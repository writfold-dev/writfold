//! The edge: where the terminal's input and the engine's events meet the
//! paint loop. Input is read and edited on its own thread: the prompt
//! editor lives there, so typing, a paste or a wide glyph never waits on a
//! model, a tool or Core. What it sends is lossless and arrives through a
//! bounded queue that never drops: a full queue makes the reader wait, it
//! does not lose a key. The loop does at most [`PASS_EVENTS`] events or
//! [`PASS_TIME`] of engine work before it paints, and sleeps on the queue
//! with no timer when nothing is due, so an idle session wakes for nothing.
use crate::editor::Draft;
use ratatui::crossterm::event::{
    self, Event as Key, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::Duration;

/// Engine events handled in one pass before the frame is painted.
pub const PASS_EVENTS: usize = 64;
/// Engine time spent in one pass before the frame is painted.
pub const PASS_TIME: Duration = Duration::from_millis(2);
/// Input waiting to be handled. Lossless: a full queue blocks the reader.
const QUEUE: usize = 256;

/// A move in the output pager.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page {
    Open,
    Close,
    Up,
    Down,
    /// A screenful up.
    Back,
    /// A screenful down.
    Forward,
    Top,
    Bottom,
}

/// What the terminal said, in the loop's terms.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Input {
    /// The prompt as it now stands, and the cursor's byte offset in it.
    Draft { text: String, cursor: usize },
    /// The operator sent the prompt.
    Submit(String),
    /// Esc: stop what is running.
    Interrupt,
    /// Ctrl+C or Ctrl+D on an empty prompt: leave.
    Quit,
    /// The terminal changed size.
    Resize,
    /// A key while the output pager is open, or the key that opens it.
    Page(Page),
}

/// The editor's side of the input thread: the prompt, and whether the
/// pager has the keys.
#[derive(Default)]
pub struct Reader {
    draft: Draft,
    paging: bool,
}

fn ctrl(key: &KeyEvent, letter: char) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char(letter)
}

fn page(key: &KeyEvent) -> Option<Page> {
    if ctrl(key, 'o') {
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

impl Reader {
    fn draft(&self) -> Input {
        Input::Draft {
            text: self.draft.text().to_owned(),
            cursor: self.draft.before().len(),
        }
    }

    fn submit(&mut self) -> Option<Input> {
        let text = self.draft.text().trim().to_owned();
        if text.is_empty() {
            return None;
        }
        self.draft = Draft::default();
        Some(Input::Submit(text))
    }

    fn key(&mut self, key: KeyEvent) -> Vec<Input> {
        if self.paging {
            let moved = page(&key);
            self.paging = moved != Some(Page::Close);
            return moved.map(Input::Page).into_iter().collect();
        }
        let empty = self.draft.text().is_empty();
        if ctrl(&key, 'o') {
            self.paging = true;
            return vec![Input::Page(Page::Open)];
        }
        if (ctrl(&key, 'c') || ctrl(&key, 'd')) && empty {
            return vec![Input::Quit];
        }
        if ctrl(&key, 'c') {
            self.draft = Draft::default();
            return vec![self.draft()];
        }
        match key.code {
            KeyCode::Esc => vec![Input::Interrupt],
            KeyCode::Enter if !key.modifiers.contains(KeyModifiers::ALT) => {
                let sent = self.submit();
                sent.into_iter().chain([self.draft()]).collect()
            }
            KeyCode::Enter => {
                self.draft.insert("\n");
                vec![self.draft()]
            }
            _ => {
                self.draft.key(key);
                vec![self.draft()]
            }
        }
    }

    /// What one terminal event means: none, one or two inputs.
    pub fn read(&mut self, event: Key) -> Vec<Input> {
        match event {
            Key::Key(key) if key.kind != KeyEventKind::Release => self.key(key),
            Key::Paste(text) if !self.paging => {
                self.draft.insert(&text);
                vec![self.draft()]
            }
            Key::Resize(..) => vec![Input::Resize],
            _ => Vec::new(),
        }
    }
}

fn reader(to: &SyncSender<Input>) {
    let mut state = Reader::default();
    while let Ok(event) = event::read() {
        for input in state.read(event) {
            if to.send(input).is_err() {
                return;
            }
        }
    }
}

/// Start reading and editing the terminal's input on its own thread.
pub fn input() -> Receiver<Input> {
    let (to, from) = mpsc::sync_channel(QUEUE);
    std::thread::spawn(move || reader(&to));
    from
}

/// Wait for input until `timeout`, or with no timer at all when `None`.
/// `None` back means nothing arrived in time; a closed queue reads as
/// `Quit`.
pub fn wait(from: &Receiver<Input>, timeout: Option<Duration>) -> Option<Input> {
    match timeout {
        None => Some(from.recv().unwrap_or(Input::Quit)),
        Some(limit) => match from.recv_timeout(limit) {
            Ok(input) => Some(input),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Input::Quit),
        },
    }
}

#[cfg(test)]
mod tests;
