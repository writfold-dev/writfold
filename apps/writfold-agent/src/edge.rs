//! The edge (#1796, one owner of the screen):
//! - The reader thread ONLY reads terminal events, stamps each with the
//!   earliest time it could have arrived (`came_ms`) and the time it was read
//!   (`read_ms`), emits standstill/return notices, and pushes them into the
//!   single lossless [`Queue`]. It owns no draft, no box, no list, and shares
//!   nothing with the owner except the queue and [`look::ReaderWake`].
//! - [`Reader`] lives on the owner thread alongside [`crate::present::Present`]
//!   and calls the Lean-proved [`owner::ScreenOwner`] synchronously on every
//!   event, eliminating cross-thread flags, locks, and waits.
use crate::editor::{Draft, Pastes, Refused};
use crate::queue::{Queue, Taken};
use crate::recall::{Pending, Recall};
use crate::wake::Bell;
use crossterm::event::{
    Event as Key, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use look::{Looked, RawEvent, ReaderWake};
use pick::Local;
use std::sync::Arc;
use std::time::{Duration, Instant};
use writfold_harness::intake::Class;
use writfold_harness_view::inert::Unseen;
use writfold_harness_view::picker::{self, Key as PickKey, Mode, Picker};

/// Engine events handled in one pass before the frame is painted.
pub const PASS_EVENTS: usize = 64;
/// Engine time spent in one pass before the frame is painted.
pub const PASS_TIME: Duration = Duration::from_millis(2);
/// Input waiting to be handled. Lossless: a full queue blocks the reader.
const QUEUE: usize = 256;
/// How long leaving waits for the history to be written.
const KEPT: Duration = Duration::from_secs(2);

/// The owner-thread input decoder and prompt editor (#1796).
#[derive(Default)]
pub struct Reader {
    draft: Draft,
    paging: bool,
    pick: Picker,
    confirming: bool,
    armed: bool,
    mailing: bool,
    menu_closed: bool,
    esc_armed: bool,
    recall: Recall,
    mail: Draft,
    dragging: bool,
    secret: Draft,
    words: words::State,
    pending_history: Option<Pending>,
}

impl Drop for Reader {
    fn drop(&mut self) {
        if let Some(history) = &self.pending_history {
            history.wait(KEPT);
        }
    }
}

fn ctrl(key: &KeyEvent, letter: char) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char(letter)
}

fn pasted(put: Result<Unseen, Refused>, bytes: usize, draft: Input) -> Vec<Input> {
    let said = match put {
        Ok(unseen) => unseen.any().then_some(words::Said::Unseen(unseen)),
        Err(Refused::TooLarge) => Some(words::Said::TooLong(bytes)),
        Err(Refused::NotText) => Some(words::Said::NotText),
    };
    std::iter::once(draft)
        .chain(said.map(Input::File))
        .collect()
}

impl Reader {
    pub fn set_recall(&mut self, recall: Recall) {
        self.pending_history = recall.pending();
        self.recall = recall;
    }

    pub fn take_recall(&mut self) -> (Recall, Option<Pending>) {
        (
            std::mem::take(&mut self.recall),
            self.pending_history.take(),
        )
    }

    pub fn restore_recall(&mut self, recall: Recall, pending: Option<Pending>) {
        self.recall = recall;
        self.pending_history = pending;
    }

    pub fn draft_non_empty(&self) -> bool {
        !self.draft.text().is_empty()
    }

    pub fn list_open(&self, local: &Local) -> bool {
        self.mailing || self.pick.mode != Mode::Off || local.rewinding
    }

    /// Direct synchronous owner updates (replacing cross-thread Shared flags).
    pub fn close_picker(&mut self) {
        self.pick = Picker::default();
        self.confirming = false;
        self.refuse_mail();
    }

    pub fn move_picker(&mut self, mode: Mode) {
        self.pick.mode = mode;
        self.confirming = false;
        if mode == Mode::Off {
            self.refuse_mail();
        }
    }

    pub fn refuse_mail(&mut self) {
        self.mailing = false;
        self.mail = Draft::default();
    }

    pub fn open_pager(&mut self) {
        self.paging = true;
    }

    pub fn put_in(&mut self, text: &str, local: &Local) {
        match writfold_harness_view::words::row_of(text, &local.skills) {
            Some(id) => {
                self.draft.clear();
                self.draft.begin_skill(id);
            }
            None => self.brought_back(text),
        }
    }

    fn pick(&mut self, key: Option<PickKey>) -> Vec<Input> {
        key.map_or_else(Vec::new, |key| {
            self.confirming = key == PickKey::Stop;
            self.pick.mode = picker::after(self.pick.mode, key);
            if key == PickKey::Mail {
                self.mailing = true;
                self.mail = Draft::default();
                return vec![self.mail_draft(), Input::Pick(key)];
            }
            vec![Input::Pick(key)]
        })
    }

    fn mail_draft(&self) -> Input {
        Input::MailDraft {
            text: self.mail.text().to_owned(),
            cursor: self.mail.before().len(),
            pastes: self.mail.pastes(),
        }
    }

    fn mail_key(&mut self, key: &KeyEvent) -> Vec<Input> {
        if key.code == KeyCode::Esc && self.mail.escape() {
            return vec![self.mail_draft()];
        }
        if key.code == KeyCode::Tab && self.mail.tab() {
            return vec![self.mail_draft()];
        }
        if key.code == KeyCode::Esc || ctrl(key, 'c') {
            self.refuse_mail();
            return vec![Input::Pick(PickKey::Cancel)];
        }
        let sends = key.code == KeyCode::Enter
            && !key
                .modifiers
                .intersects(KeyModifiers::ALT | KeyModifiers::SHIFT)
            && !self.mail.continues();
        if sends {
            if self.mail.text().trim().is_empty() {
                return Vec::new();
            }
            if let Some(bytes) = self.mail.over() {
                return vec![Input::File(words::Said::Over(bytes))];
            }
            self.mailing = false;
            return vec![Input::Pick(PickKey::Send)];
        }
        self.mail.key(*key);
        vec![self.mail_draft()]
    }

    fn picking(&mut self, key: &KeyEvent, local: &Local) -> Option<Vec<Input>> {
        if self.mailing {
            return Some(self.mail_key(key));
        }
        if self.confirming && self.pick.mode != Mode::Off {
            self.confirming = false;
            return Some(vec![Input::Pick(pick::answer(key))]);
        }
        match self.pick.mode {
            Mode::List => Some(self.pick(pick::list(key))),
            Mode::Open => match pick::open(key) {
                Some(key) => Some(self.pick(Some(key))),
                None => Some(
                    pick::page(key)
                        .filter(|moved| *moved != Page::Close)
                        .map(Input::Page)
                        .into_iter()
                        .collect(),
                ),
            },
            Mode::Off => {
                let enters = key.code == KeyCode::Down && key.modifiers.is_empty();
                if ctrl(key, 't') && local.rows {
                    return Some(self.pick(Some(PickKey::Jump)));
                }
                (enters && self.draft.on_last_row() && local.rows)
                    .then(|| self.pick(Some(PickKey::Down)))
            }
        }
    }

    fn draft(&self, local: &Local) -> Input {
        Input::Draft {
            text: self.draft.text().to_owned(),
            cursor: self.draft.before().len(),
            pastes: Pastes {
                leads: self.prompts(local),
                ..self.draft.pastes()
            },
        }
    }

    fn key(&mut self, key: KeyEvent, local: &Local) -> Vec<Input> {
        if self.paging {
            let moved = pick::page(&key);
            self.paging = moved != Some(Page::Close);
            return moved.map(Input::Page).into_iter().collect();
        }
        if ctrl(&key, 'c') && local.picked {
            return vec![Input::Copy];
        }
        if local.login != 0 {
            return self.login_key(&key, local);
        }
        if local.rewinding {
            return Self::rewinding(&key);
        }
        if self.pick.mode == Mode::Off
            && !self.mailing
            && let Some(inputs) = self.under(&key, local)
        {
            return inputs;
        }
        if local.full
            && self.pick.mode != Mode::Open
            && let Some(by) = mouse::scrolls(&key)
        {
            return vec![Input::Scroll(by)];
        }
        if let Some(inputs) = self.picking(&key, local) {
            return inputs;
        }
        if key.code == KeyCode::BackTab {
            return vec![Input::Mode];
        }
        let empty = self.draft.text().is_empty();
        let was_armed = std::mem::take(&mut self.esc_armed);
        if ctrl(&key, 'o') {
            self.paging = true;
            return vec![Input::Page(Page::Open)];
        }
        let armed = std::mem::take(&mut self.armed);
        if ctrl(&key, 'd') && empty || ctrl(&key, 'c') && empty && armed {
            return vec![Input::Quit];
        }
        if ctrl(&key, 'c') && empty {
            self.armed = true;
            return vec![Input::Arm];
        }
        if ctrl(&key, 'c') {
            self.draft.clear();
            return vec![self.draft(local)];
        }
        self.edit(key, (empty, was_armed), local)
    }

    fn edit(
        &mut self,
        key: KeyEvent,
        (empty, was_armed): (bool, bool),
        local: &Local,
    ) -> Vec<Input> {
        match key.code {
            KeyCode::Esc if self.draft.escape() => vec![self.draft(local)],
            KeyCode::Tab if self.draft.tab() => vec![self.draft(local)],
            KeyCode::Esc if empty && was_armed => vec![Input::Rewind(Rewind::Open)],
            KeyCode::Esc => {
                self.esc_armed = empty;
                vec![Input::Interrupt]
            }
            KeyCode::Enter
                if !key
                    .modifiers
                    .intersects(KeyModifiers::ALT | KeyModifiers::SHIFT)
                    && !self.draft.continues() =>
            {
                self.send(local)
            }
            _ => {
                self.draft.key(key);
                self.menu_closed = false;
                vec![self.draft(local)]
            }
        }
    }

    fn recalled(&mut self, key: &KeyEvent, local: &Local) -> Option<Vec<Input>> {
        let plain = key.modifiers.is_empty();
        let empty = self.draft.text().is_empty();
        if key.code == KeyCode::Up && plain && empty && local.waiting {
            return Some(vec![Input::TakeBack]);
        }
        let text = match key.code {
            KeyCode::Up if plain && (self.draft.text().is_empty() || self.recall.browsing()) => {
                if self.prompts(local) {
                    self.recall.note_prompt(self.draft.text());
                }
                self.recall.older(self.draft.text())
            }
            KeyCode::Down if plain && self.recall.browsing() => self.recall.newer(),
            KeyCode::Up | KeyCode::Down if plain => return None,
            _ => {
                self.recall.stop();
                return None;
            }
        }?;
        self.brought_back(&text);
        Some(vec![self.draft(local)])
    }

    fn brought_back(&mut self, text: &str) {
        self.draft.clear();
        self.draft.bring_back(text);
        if self.recall.was_prompt(text) {
            self.draft.as_prompt();
        }
        self.menu_closed = false;
    }
}

/// The mail message as sent, resetting the mail draft (#1804).
pub fn take_mail_sent(reader: &mut Reader) -> Option<String> {
    let text = reader.mail.sent().0.to_owned();
    reader.mail = Draft::default();
    (!text.trim().is_empty()).then_some(text)
}

/// The reader thread (#1796): reads terminal events, stamps each with
/// `(came_ms, read_ms)`, emits standstill/return notices, and pushes them to
/// the single queue. It decides nothing and holds no UI state.
fn reader(to: &Queue<Input>, wake: Arc<ReaderWake>) {
    if let Ok(size) = crossterm::terminal::size() {
        wake.begins_at(size);
    }
    let mut looked = Looked::default();
    for event in early::waiting() {
        let now = wake.now_ms();
        let raw = RawEvent::Event {
            event,
            came_ms: 0,
            read_ms: now,
        };
        if to.send(Class::Lossless, Input::Terminal(raw)).is_err() {
            return;
        }
    }
    loop {
        match wake.next_event(&mut looked) {
            Ok(raw) => {
                if to.send(Class::Lossless, Input::Terminal(raw)).is_err() {
                    return;
                }
            }
            Err(_) => return,
        }
    }
}

/// The owner's end of the single queue; dropping it closes the queue and
/// stops the reader thread.
pub struct Keys(Queue<Input>, Arc<ReaderWake>);

impl Keys {
    pub fn waiting(&self) -> bool {
        self.0.waiting()
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        self.0.close();
        self.1.wakes_nobody();
    }
}

/// Start reading and stamping terminal events on the reader thread.
pub fn input(wake: Arc<ReaderWake>) -> Keys {
    input_with(wake, &Bell::default())
}

/// Start the reader thread with a [`Bell`] that nudges the single queue.
pub fn input_with(wake: Arc<ReaderWake>, bell: &Bell) -> Keys {
    let queue = Queue::new(QUEUE);
    let woken = queue.clone();
    bell.calls(move || woken.nudge(0, Input::Wake));
    let to = queue.clone();
    gone::watch(queue.clone());
    let keys = Keys(queue, wake.clone());
    let read = move || reader(&to, wake);
    if !writfold_runtime::threads::spawn_named("keys", read) {
        keys.0.close();
    }
    keys
}

/// Wait for an item on the queue until `at`.
pub fn wait_until(from: &Keys, at: Instant) -> Option<Input> {
    match from.0.recv_until(at) {
        Taken::Item(input) => Some(input),
        Taken::Timeout => None,
        Taken::Closed => Some(Input::Quit),
    }
}

/// Wait for an item on the queue until `timeout`, or with no timer when `None`.
pub fn wait(from: &Keys, timeout: Option<Duration>) -> Option<Input> {
    match timeout {
        None => Some(from.0.recv().unwrap_or(Input::Quit)),
        Some(limit) => match from.0.recv_timeout(limit) {
            Taken::Item(input) => Some(input),
            Taken::Timeout => None,
            Taken::Closed => Some(Input::Quit),
        },
    }
}

mod early;
mod gone;
mod input;
mod lists;
pub mod look;
mod mouse;
pub mod owner;
pub mod pick;
mod route;
mod screen;
pub use input::{Input, Page, Rewind};
pub use screen::ScreenKey;
mod sign_in;
#[cfg(test)]
mod tests;
pub mod words;
