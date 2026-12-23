//! The edge: where the terminal's input and the engine's events meet the
//! paint loop. Input is read and edited on its own thread: the prompt
//! editor lives there, so typing, a paste or a wide glyph never waits on a
//! model, a tool or Core. What it sends is lossless and arrives through a
//! bounded queue that never drops: a full queue makes the reader wait, it
//! does not lose a key. The loop does at most [`PASS_EVENTS`] events or
//! [`PASS_TIME`] of engine work before it paints, and sleeps on the queue
//! with no timer when nothing is due, so an idle session wakes for nothing.
use crate::editor::Draft;
use crate::full::Move;
use crate::queue::{Queue, Taken};
use crate::recall::{Pending, Recall};
use crossterm::event::{
    Event as Key, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use pick::Shared;
use std::sync::Arc;
use std::time::{Duration, Instant};
use writfold_harness::intake::{Class, Merge};
use writfold_harness_view::list;
use writfold_harness_view::picker::{self, Key as PickKey, Mode, Picker};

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

/// The keys of the rewind list: Esc pressed twice on an empty prompt opens
/// it, and while it is open these are the only keys.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rewind {
    Open,
    Key(list::Key),
    Close,
}

/// What the terminal said, in the loop's terms.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Input {
    /// The prompt as it now stands, and the cursor's byte offset in it.
    Draft {
        text: String,
        cursor: usize,
    },
    /// The operator sent the prompt.
    Submit(String),
    /// Up on an empty prompt while messages wait (#872).
    TakeBack,
    /// Esc: stop what is running.
    Interrupt,
    /// Ctrl+C or Ctrl+D on an empty prompt: leave.
    Quit,
    /// The first Ctrl+C on an empty prompt: a second one leaves.
    Arm,
    /// The terminal changed size.
    Resize,
    /// A key while the output pager is open, or the key that opens it.
    Page(Page),
    /// A key of the `/usage` screen.
    Screen(ScreenKey),
    /// A key for the agent picker.
    Pick(PickKey),
    /// The line of mail being written, and the cursor's byte offset in it.
    MailDraft {
        text: String,
        cursor: usize,
    },
    /// A key of the decision box, which has the keys while it is armed.
    Box(writfold_harness_view::decide::Key),
    /// Shift+Tab: switch between auto and confirm (#550).
    Mode,
    /// A key of the rewind list (#454).
    Rewind(Rewind),
    /// A key of the command menu, which has the keys while the prompt
    /// begins with `/`.
    Menu(writfold_harness_view::slash::Key),
    /// A key of the login box's choosing and waiting stages.
    Login(crate::login::Key),
    /// The hidden key being typed: how many characters, never which.
    Masked(usize),
    /// Enter on the hidden key: the text, which prints as nothing.
    Entered(crate::auth::Hidden),
    /// A press of the left mouse button, in the terminal's cells, and when
    /// it was read: presses in a row are counted by that, not by when the
    /// presenter gets to them (#1143).
    Click {
        column: u16,
        row: u16,
        at: Instant,
    },
    /// The full screen's window, moved by a key or the wheel (#873).
    Scroll(Move),
    /// The pointer moved with the button down, and the button went up.
    Drag {
        column: u16,
        row: u16,
    },
    Release,
    /// Esc while text is being selected.
    Unpick,
    /// Ctrl+C while text is selected.
    Copy,
}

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
}

fn ctrl(key: &KeyEvent, letter: char) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char(letter)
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
        if key.code == KeyCode::Enter {
            return Vec::new();
        }
        self.mail.key(*key);
        vec![self.mail_draft()]
    }

    /// A key the picker takes, if it has the keys or this key enters it.
    fn picking(&mut self, key: &KeyEvent) -> Option<Vec<Input>> {
        if self.shared.take_closed() {
            self.pick = Picker::default();
            self.confirming = false;
        }
        if let Some(mode) = self.shared.take_moved() {
            self.pick.mode = mode;
            self.confirming = false;
        }
        if self.shared.take_mail_refused() || self.pick.mode == Mode::Off {
            self.mailing = false;
        }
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
        }
    }

    fn submit(&mut self) -> Option<Input> {
        let text = self.draft.text().trim().to_owned();
        if text.is_empty() {
            return None;
        }
        self.recall.remember(&text);
        self.draft = Draft::default();
        Some(Input::Submit(text))
    }

    fn key(&mut self, key: KeyEvent) -> Vec<Input> {
        if self.shared.take_paged() {
            self.paging = true;
        }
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
        if self.shared.boxed() && ctrl(&key, 'o') {
            // The whole request, in the pager; the box has no keys while it
            // is read.
            self.paging = true;
            return vec![Input::Page(Page::Open)];
        }
        if let Some(text) = self.shared.take_loaded() {
            self.draft = Draft::default();
            self.draft.insert(&text);
            self.menu_closed = false;
        }
        if self.shared.rewinding() {
            return Self::rewinding(&key);
        }
        if self.shared.boxed() {
            let typing = self.shared.typing();
            return pick::decide(&key, typing)
                .map(Input::Box)
                .into_iter()
                .collect();
        }
        if self.pick.mode == Mode::Off
            && !self.mailing
            && let Some(inputs) = self.menu(&key)
        {
            return inputs;
        }
        if self.pick.mode == Mode::Off
            && !self.mailing
            && let Some(inputs) = self.recalled(&key)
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
            self.draft = Draft::default();
            return vec![self.draft()];
        }
        self.edit(key, (empty, was_armed))
    }

    /// Esc, Enter and the editor's own keys.
    fn edit(&mut self, key: KeyEvent, (empty, was_armed): (bool, bool)) -> Vec<Input> {
        match key.code {
            KeyCode::Esc if empty && was_armed => vec![Input::Rewind(Rewind::Open)],
            KeyCode::Esc => {
                self.esc_armed = empty;
                vec![Input::Interrupt]
            }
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
                self.recall.older(self.draft.text())
            }
            KeyCode::Down if plain && self.recall.browsing() => self.recall.newer(),
            KeyCode::Up | KeyCode::Down if plain => return None,
            _ => {
                self.recall.stop();
                return None;
            }
        }?;
        self.draft = Draft::default();
        self.draft.insert(&text);
        self.menu_closed = false;
        Some(vec![self.draft()])
    }

    /// What one terminal event means: none, one or two inputs.
    pub fn read(&mut self, event: Key) -> Vec<Input> {
        self.read_at(event, Instant::now())
    }

    /// [`Reader::read`], for an event read at `at`.
    pub(crate) fn read_at(&mut self, event: Key, at: Instant) -> Vec<Input> {
        if self.drops(&event) {
            return vec![Input::Unpick];
        }
        if self.shared.screen() {
            return self.under_screen(event, at);
        }
        match event {
            Key::Key(key) if key.kind != KeyEventKind::Release => self.key(key),
            Key::Paste(text) if self.shared.login() == 2 => {
                self.secret.insert(&text.replace(['\r', '\n'], ""));
                vec![Input::Masked(self.secret.text().chars().count())]
            }
            Key::Paste(_) if self.shared.login() != 0 => Vec::new(),
            Key::Paste(text) if self.mailing => {
                self.mail.insert(&text.replace(['\r', '\n'], " "));
                vec![self.mail_draft()]
            }
            Key::Paste(text) if !self.paging => {
                self.draft.insert(&text);
                vec![self.draft()]
            }
            Key::Resize(..) => vec![Input::Resize],
            Key::Mouse(mouse) if mouse.kind == MouseEventKind::Down(MouseButton::Left) => {
                vec![Input::Click {
                    column: mouse.column,
                    row: mouse.row,
                    at,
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
    while let Ok(event) = shared.next_event() {
        for input in state.read(event) {
            // Lossless: a full queue makes the reader wait; a closed one
            // means the loop has gone.
            if to.send(Class::Lossless, input).is_err() {
                return;
            }
        }
    }
}

/// An input is never merged (the reader sends every one as lossless); the
/// trait only lets the queue hold it.
impl Merge for Input {
    fn merge(&mut self, later: Self) {
        *self = later;
    }
}

/// The loop's end of the input queue; dropping it closes the queue, which
/// ends the reader's next send.
pub struct Keys(Queue<Input>, Option<Pending>);

/// How long leaving waits for the history to be written.
const KEPT: Duration = Duration::from_secs(2);

impl Drop for Keys {
    fn drop(&mut self) {
        self.0.close();
        if let Some(history) = &self.1 {
            history.wait(KEPT);
        }
    }
}

/// Start reading and editing the terminal's input on its own thread.
/// `shared` is how the loop tells the reader about the agent picker.
pub fn input(shared: Arc<Shared>) -> Keys {
    input_with(shared, Recall::off())
}

/// The same, with the prompts of earlier sessions to recall (#454).
pub fn input_with(shared: Arc<Shared>, recall: Recall) -> Keys {
    let queue = Queue::new(QUEUE);
    let (to, history) = (queue.clone(), recall.pending());
    std::thread::spawn(move || reader(&to, shared, recall));
    Keys(queue, history)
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

mod lists;
mod mouse;
pub mod pick;
mod screen;
pub use screen::ScreenKey;
mod sign_in;
#[cfg(test)]
mod tests;
