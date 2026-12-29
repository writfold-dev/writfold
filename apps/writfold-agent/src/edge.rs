//! The edge: where the terminal's input and the engine's events meet the
//! paint loop. Input is read and edited on its own thread: the prompt
//! editor lives there, so typing, a paste or a wide glyph never waits on a
//! model, a tool or Core. What it sends is lossless and arrives through a
//! bounded queue that never drops: a full queue makes the reader wait, it
//! does not lose a key. The loop does at most [`PASS_EVENTS`] events or
//! [`PASS_TIME`] of engine work before it paints, and sleeps on the queue
//! with no timer when nothing is due, and the input thread sleeps in a read
//! while no box stands (`look`), so an idle session wakes for nothing.
use crate::editor::{Draft, Pastes, Refused};
use crate::queue::{Queue, Taken};
use crate::recall::{Pending, Recall};
use crate::wake::Bell;
use crossterm::event::{
    Event as Key, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use pick::Shared;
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

/// The editor's side of the input thread: the prompt, and whether the
/// pager has the keys.
#[derive(Default)]
pub struct Reader {
    draft: Draft,
    paging: bool,
    /// Where the picker is, followed from the keys it was sent (only its
    /// mode is used here).
    pick: Picker,
    /// A stop waits for its answer: the next key is `y` or not.
    confirming: bool,
    /// A Ctrl+C on an empty prompt waits for a second one.
    armed: bool,
    /// One line of mail is being written; the keys are its editor's.
    mailing: bool,
    /// Esc closed the command menu for the text as it stands.
    menu_closed: bool,
    /// The last key was Esc on an empty prompt: a second one rewinds.
    esc_armed: bool,
    /// The prompts sent before, recalled with Up and Down (#454).
    recall: Recall,
    mail: Draft,
    /// A selection is being dragged: Esc drops it and does nothing else.
    dragging: bool,
    /// The key typed in the login box. Never sent as text, never recalled.
    secret: Draft,
    shared: Arc<Shared>,
    /// Unified `/` skills and `@` files list state (#1686).
    words: words::State,
    /// When nothing was there to read.
    looked: board::Looked,
}

fn ctrl(key: &KeyEvent, letter: char) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char(letter)
}

/// What a paste of `bytes` gives: the draft as it stands, and what is to be
/// said of the paste.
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
    pub fn new(shared: Arc<Shared>) -> Self {
        Reader {
            shared,
            ..Reader::default()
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
        }
    }

    /// A key while one line of mail is being written: Enter sends it (a
    /// blank line does nothing), Esc drops it, anything else edits it.
    fn mail_key(&mut self, key: &KeyEvent) -> Vec<Input> {
        let ends = key.code == KeyCode::Esc || ctrl(key, 'c');
        if ends || (key.code == KeyCode::Enter && !self.mail.text().trim().is_empty()) {
            self.mailing = false;
            let which = if ends { PickKey::Cancel } else { PickKey::Send };
            return vec![Input::Pick(which)];
        }
        // One line: nothing starts another.
        if key.code == KeyCode::Enter || ctrl(key, 'j') {
            return Vec::new();
        }
        self.mail.key(*key);
        vec![self.mail_draft()]
    }

    /// A key the picker takes, if it has the keys or this key enters it.
    fn picking(&mut self, key: &KeyEvent) -> Option<Vec<Input>> {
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
                if ctrl(key, 't') && self.shared.rows() {
                    return Some(self.pick(Some(PickKey::Jump)));
                }
                (enters && self.draft.on_last_row() && self.shared.rows())
                    .then(|| self.pick(Some(PickKey::Down)))
            }
        }
    }

    fn draft(&self) -> Input {
        Input::Draft {
            text: self.draft.text().to_owned(),
            cursor: self.draft.before().len(),
            pastes: Pastes {
                leads: self.prompts(),
                ..self.draft.pastes()
            },
        }
    }

    fn key(&mut self, key: KeyEvent) -> Vec<Input> {
        // While the pager reads, the keys are its, whatever the box says.
        if self.paging {
            let moved = pick::page(&key);
            self.paging = moved != Some(Page::Close);
            return moved.map(Input::Page).into_iter().collect();
        }
        if ctrl(&key, 'c') && self.shared.picked() {
            return vec![Input::Copy];
        }
        if self.shared.login() != 0 {
            return self.login_key(&key);
        }
        if self.shared.rewinding() {
            return Self::rewinding(&key);
        }
        if self.pick.mode == Mode::Off
            && !self.mailing
            && let Some(inputs) = self.under(&key)
        {
            return inputs;
        }
        // After the lists under the prompt, which page with the same keys.
        if self.shared.full()
            && self.pick.mode != Mode::Open
            && let Some(by) = mouse::scrolls(&key)
        {
            return vec![Input::Scroll(by)];
        }
        if let Some(inputs) = self.picking(&key) {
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
            return vec![self.draft()];
        }
        self.edit(key, (empty, was_armed))
    }

    /// Esc, Enter and the editor's own keys.
    fn edit(&mut self, key: KeyEvent, (empty, was_armed): (bool, bool)) -> Vec<Input> {
        match key.code {
            // A paste at the cursor closes first; the next Esc is the turn's.
            KeyCode::Esc if self.draft.escape() => vec![self.draft()],
            KeyCode::Tab if self.draft.tab() => vec![self.draft()],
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
                self.send()
            }
            _ => {
                self.draft.key(key);
                self.menu_closed = false;
                vec![self.draft()]
            }
        }
    }

    /// Up on an empty prompt recalls the last prompt sent, and Up and Down
    /// walk the others; a Down that is not walking is the picker's. Any
    /// other key makes what is on screen the operator's own.
    fn recalled(&mut self, key: &KeyEvent) -> Option<Vec<Input>> {
        let plain = key.modifiers.is_empty();
        let empty = self.draft.text().is_empty();
        if key.code == KeyCode::Up && plain && empty && self.shared.waiting() {
            return Some(vec![Input::TakeBack]);
        }
        let text = match key.code {
            KeyCode::Up if plain && (self.draft.text().is_empty() || self.recall.browsing()) => {
                // Down comes back to what was typed, as what it was.
                if self.prompts() {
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
        Some(vec![self.draft()])
    }

    /// A text the draft held, was sent or is in the history takes the
    /// draft's place, still a prompt if it was sent as one (#1511).
    fn brought_back(&mut self, text: &str) {
        self.draft.clear();
        self.draft.bring_back(text);
        if self.recall.was_prompt(text) {
            self.draft.as_prompt();
        }
        self.menu_closed = false;
    }

    /// The loop wrote the prompt: a skill picked in its list, or a text it
    /// brought back.
    fn put_in(&mut self, text: &str) {
        let known = self.shared.skills.known();
        match writfold_harness_view::words::row_of(text, &known) {
            Some(id) => {
                self.draft.clear();
                self.draft.begin_skill(id);
            }
            None => self.brought_back(text),
        }
    }

    /// What one terminal event means: the inputs, and the file list's word
    /// when it changed.
    #[cfg(test)]
    pub fn read(&mut self, event: Key) -> Vec<Input> {
        self.read_at(event, Instant::now())
    }

    /// [`Reader::read`] at `at`, of an event that was not there before.
    #[cfg(test)]
    pub(crate) fn read_at(&mut self, event: Key, at: Instant) -> Vec<Input> {
        self.looked.nothing(at);
        self.take(event, at)
    }

    /// An event read at `at`. It was there no earlier than the reader last
    /// found nothing to read.
    fn take(&mut self, event: Key, at: Instant) -> Vec<Input> {
        let mut out = self.event(event, at);
        self.say_word(&mut out);
        let removed = self.draft.take_removed();
        out.extend(removed.map(|number| Input::File(words::Said::Removed(number))));
        self.tell_prompt();
        self.shared.ask_menu(&out);
        out
    }

    fn event(&mut self, event: Key, at: Instant) -> Vec<Input> {
        if self.drops(&event) {
            return vec![Input::Unpick];
        }
        if self.hushed(&event) {
            return Vec::new();
        }
        self.follow();
        if let Some(inputs) = self.for_the_box(&event, at) {
            return inputs;
        }
        if self.shared.screen() {
            return self.under_screen(event, at);
        }
        match event {
            Key::Key(key) if key.kind != KeyEventKind::Release => self.key(key),
            Key::Paste(text) if self.shared.login() == 2 => {
                // A key holds no control character: one is not put.
                let key = crate::editor::clean(&text.replace(['\r', '\n'], ""));
                self.secret.bring_back(&key);
                vec![Input::Masked(self.secret.text().chars().count())]
            }
            Key::Paste(_) if self.shared.login() != 0 => Vec::new(),
            Key::Paste(text) if self.mailing => {
                // One line: each line end is a space.
                let line = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
                let put = self.mail.insert(&line);
                pasted(put, text.len(), self.mail_draft())
            }
            Key::Paste(text) if !self.paging => {
                let put = self.draft.paste(&text);
                let folded = put.ok().and_then(|put| put.folded);
                let mut out = pasted(put.map(|put| put.unseen), text.len(), self.draft());
                out.extend(folded.map(|size| Input::File(words::Said::Folded(size))));
                out
            }
            Key::Resize(..) => vec![Input::Resize],
            Key::Mouse(mouse) if mouse.kind == MouseEventKind::Down(MouseButton::Left) => {
                vec![Input::Click {
                    column: mouse.column,
                    row: mouse.row,
                    at,
                    from: self.looked.from(at),
                }]
            }
            Key::Mouse(mouse) => self.mouse(mouse),
            _ => Vec::new(),
        }
    }
}

fn reader(to: &Queue<Input>, shared: Arc<Shared>, recall: Recall) {
    let mut state = Reader::new(shared.clone());
    state.recall = recall;
    if let Ok(size) = crossterm::terminal::size() {
        shared.begins_at(size);
    }
    let mut early = early::waiting().into_iter();
    loop {
        let inputs = if state.waits_for_pick() {
            let inputs = words::answer(&mut state);
            shared.ask_menu(&inputs);
            inputs
        } else {
            let event = early.next();
            match event.map_or_else(|| shared.next_event(&mut state.looked), Ok) {
                Ok(event) => board::stamped(state.take(event, Instant::now()), &shared),
                Err(_) => return,
            }
        };
        for input in inputs {
            // Lossless: a full queue makes the reader wait; a closed one
            // means the loop has gone.
            if to.send(Class::Lossless, input).is_err() {
                return;
            }
        }
        shared.await_menu();
    }
}

/// The loop's end of the input queue; dropping it closes the queue, which
/// ends the reader's next send.
pub struct Keys(Queue<Input>, Option<Pending>, Arc<Shared>);

/// How long leaving waits for the history to be written.
const KEPT: Duration = Duration::from_secs(2);

impl Keys {
    /// Whether something came that was not taken yet.
    pub fn waiting(&self) -> bool {
        self.0.waiting()
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        self.0.close();
        self.2.wakes_nobody();
        if let Some(history) = &self.1 {
            history.wait(KEPT);
        }
    }
}

/// Start reading and editing the terminal's input on its own thread.
/// `shared` is how the loop tells the reader about the agent picker.
pub fn input(shared: Arc<Shared>) -> Keys {
    input_with(shared, Recall::off(), &Bell::default())
}

/// The same, with the prompts of earlier sessions to recall (#454).
pub fn input_with(shared: Arc<Shared>, recall: Recall, wake: &Bell) -> Keys {
    let queue = Queue::new(QUEUE);
    let woken = queue.clone();
    wake.calls(move || woken.nudge(0, Input::Wake));
    let (to, history) = (queue.clone(), recall.pending());
    gone::watch(queue.clone());
    let keys = Keys(queue, history, shared.clone());
    let read = move || reader(&to, shared, recall);
    if !writfold_runtime::threads::spawn_named("keys", read) {
        // With no reader nothing can be typed: the closed queue ends the loop.
        keys.0.close();
    }
    keys
}

/// Wait for input until `at`: a moment, so that what is done between the
/// reckoning and the sleep makes the sleep no longer.
pub fn wait_until(from: &Keys, at: Instant) -> Option<Input> {
    match from.0.recv_until(at) {
        Taken::Item(input) => Some(input),
        Taken::Timeout => None,
        Taken::Closed => Some(Input::Quit),
    }
}

/// Wait for input until `timeout`, or with no timer at all when `None`.
/// `None` back means nothing arrived in time; a closed queue reads as
/// `Quit`.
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

pub(crate) mod board;
mod early;
mod gone;
mod input;
mod lists;
mod look;
mod mouse;
pub mod pick;
mod screen;
pub use input::{Input, Page, Rewind};
pub use screen::ScreenKey;
mod sign_in;
#[cfg(test)]
mod tests;
pub mod words;
