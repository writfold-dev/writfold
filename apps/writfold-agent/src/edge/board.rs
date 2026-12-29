//! Who has the keyboard, between the two threads (`keyboard` of the view
//! crate decides). The loop says which box it drew and when; the reader asks
//! at each key, for it alone knows the prompt and the last key as they are.
use super::{Input, Reader, ctrl, pick::Shared};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use writfold_harness_view::{
    keyboard::{Front, Goes, Keyboard, Press},
    picker::{Mode, Picker},
    slash::Key as Slash,
};

/// The longest that keys dropped under a box keep a screen's keys from being
/// taken for what they are: a key held down does not lock it for ever.
const HUSH_CAP_MS: u64 = 5_000;

/// A longer time in which the loop neither turned nor finished a frame, past
/// the end it gave its sleep, or in which a reader that looks in turns did not
/// look, is one the program stood still in: stopped, or given no processor.
const STILL: Duration = Duration::from_millis(500);

/// The keyboard and the clock it is read by: the loop's last time, and when
/// that was.
#[derive(Debug, Default)]
pub struct Board {
    keys: Keyboard,
    clock: Option<(u64, Instant)>,
    /// When the loop last turned or finished a frame.
    alive: Option<Instant>,
    /// The end of the sleep it is in, if it is.
    sleeps: Option<Instant>,
    /// When the reader last looked for a key, while it looks in turns.
    looked: Option<Instant>,
}

/// The reader has looked again by then, unless it is held up.
const LOOKED_MS: u64 = 25;
/// And when it was, how soon the loop asks again.
const AGAIN_MS: u64 = 5;

impl Board {
    /// Whether the loop was at work shortly before `when`; if not, the box
    /// counts as not seen until its next frame.
    fn follow(&mut self, when: Instant) {
        let still = |since: Instant| when.saturating_duration_since(since) > STILL;
        let stood = self.alive.is_some_and(still) && self.sleeps.is_none_or(still);
        if stood || self.looked.is_some_and(still) {
            self.keys.lapses();
        }
    }

    fn at(&self, when: Instant) -> u64 {
        let Some((ms, base)) = self.clock else {
            return 0;
        };
        let since = |a: Instant, b: Instant| {
            u64::try_from(a.saturating_duration_since(b).as_millis()).unwrap_or(u64::MAX)
        };
        ms.saturating_add(since(when, base))
            .saturating_sub(since(base, when))
    }
}

impl Shared {
    /// The keyboard and the time now. A panic elsewhere leaves it as it was.
    fn board<T>(&self, work: impl FnOnce(&mut Keyboard, u64) -> T) -> T {
        self.board_at(Instant::now(), work)
    }

    pub(super) fn board_at<T>(
        &self,
        when: Instant,
        work: impl FnOnce(&mut Keyboard, u64) -> T,
    ) -> T {
        let mut board = match self.board.lock() {
            Ok(board) => board,
            Err(poisoned) => poisoned.into_inner(),
        };
        board.follow(when);
        let now = board.at(when);
        work(&mut board.keys, now)
    }

    /// The loop's clock, at the start of a pass. Whether the box wants a
    /// frame, for the program stood still since its last.
    pub fn clock(&self, now_ms: u64) -> bool {
        let unseen = self.board(|keys, _| keys.unseen());
        if let Ok(mut board) = self.board.lock() {
            let now = Instant::now();
            (board.clock, board.alive) = (Some((now_ms, now)), Some(now));
            board.sleeps = None;
        }
        unseen
    }

    /// The loop sleeps until `at` unless something comes: until then it does
    /// not stand still.
    pub fn sleeps(&self, at: Instant) {
        if let Ok(mut board) = self.board.lock() {
            board.sleeps = Some(at);
        }
    }

    /// The reader looked at `at` and looks again in a moment; none when it
    /// sleeps until a key comes, or is gone.
    pub(super) fn looks(&self, at: Option<Instant>) {
        // What passed since its last look is judged before it is forgotten.
        self.board(|_, _| ());
        if let Ok(mut board) = self.board.lock() {
            board.looked = at;
        }
    }

    /// The loop's clock read `now_ms` at `when`.
    #[cfg(test)]
    pub fn rebase(&self, now_ms: u64, when: Instant) {
        if let Ok(mut board) = self.board.lock() {
            (board.clock, board.alive) = (Some((now_ms, when)), Some(when));
        }
    }

    /// Another session in the same terminal: no box, and no key counted.
    pub fn restart(&self) {
        if let Ok(mut board) = self.board.lock() {
            *board = Board::default();
        }
    }

    /// The time now, by the loop's clock.
    pub fn now(&self) -> u64 {
        self.board(|_, now| now)
    }

    /// A frame with this box is on the screen, or one with no box. A reader
    /// that sleeps is woken before the box counts as shown.
    pub fn stands(&self, front: Option<Front>, asked: Option<u64>) {
        if front.is_some() && self.board(|keys, _| keys.front() != front) {
            self.wake();
        }
        let mut board = match self.board.lock() {
            Ok(board) => board,
            Err(poisoned) => poisoned.into_inner(),
        };
        let when = Instant::now();
        // In this order: a pause inside the frame makes a box that stood
        // before it unseen, the frame's end gives it a new time, and only
        // then the pause is over.
        board.follow(when);
        let now = board.at(when);
        match front {
            Some(front) => board.keys.shows(front, asked, now),
            None => board.keys.clears(),
        }
        board.alive = Some(when);
        drop(board);
        self.wakes.due.store(false, Ordering::SeqCst);
    }

    /// Whether a box stands, or an Enter pressed at `when` may still be meant
    /// for the last.
    pub(super) fn stood(&self, when: Instant) -> bool {
        self.board_at(when, |keys, now| keys.stands(now))
    }

    /// A screen covers whatever box there is.
    pub fn hide_box(&self) {
        self.board(|keys, _| keys.hides());
    }

    /// The box that has the keyboard now, or had it at `when`.
    pub fn holder(&self) -> Option<Front> {
        self.board(|keys, now| keys.holder(now))
    }

    pub fn holder_at(&self, when: Instant) -> Option<Front> {
        self.board_at(when, |keys, now| keys.holder(now))
    }

    #[cfg(test)]
    pub fn boxed(&self) -> bool {
        self.holder().is_some()
    }

    /// A box in front to which `ctrl+g` gave the keyboard, or none.
    #[cfg(test)]
    pub fn give_box(&self, given: bool) {
        self.stands(None, None);
        if given {
            self.stands(Some(Front::default()), None);
            let toggles = true;
            self.board(|keys, _| {
                keys.press(Press {
                    toggles,
                    ..Press::default()
                })
            });
        }
    }

    /// Whether the box in front takes the keyboard by itself in a moment.
    pub fn soon(&self) -> bool {
        self.board(|keys, now| keys.soon(now))
    }

    /// The keys counted so far: what a command that asks for a box was.
    pub fn counted(&self) -> u64 {
        self.board(|keys, _| keys.keys())
    }

    /// Whether the loop has a list open. The reader says what it knows itself
    /// ([`Reader::tell_prompt`]), and neither writes over the other.
    pub fn lists(&self, open: bool) {
        self.board(|keys, now| keys.lists(open, now));
    }

    /// The loop's last word on its lists.
    #[cfg(test)]
    pub fn opened(&self) -> bool {
        self.board(|keys, _| keys.opened())
    }

    /// Whether `ctrl+g` gave the box the keyboard.
    pub fn given(&self) -> bool {
        self.board(|keys, _| keys.given())
    }

    /// Something was put in the prompt that no key typed.
    pub fn put(&self) {
        self.board(|keys, now| keys.puts(now));
    }

    /// A key typed for a screen that gave way was dropped (#1120).
    pub(super) fn drop_key(&self) {
        self.board(|keys, now| keys.dropped(now, HUSH_CAP_MS));
    }

    /// Whether a second has passed with the box on the screen and no key.
    pub fn quiet(&self) -> bool {
        self.board(|keys, now| keys.quiet(now))
    }

    /// When to draw that the box has the keyboard, if no key comes before:
    /// once the reader has looked for a key after it had it. One pressed on
    /// seeing that frame is then not taken for an older one.
    pub fn gives_at(&self) -> Option<u64> {
        let quiet = self.board(|keys, _| keys.quiet_at())?;
        let board = self.board.lock().ok()?;
        let looked = board.looked.is_none_or(|looked| board.at(looked) >= quiet);
        let soon = quiet.saturating_add(LOOKED_MS);
        let now = board.at(Instant::now());
        Some(match looked || now < soon {
            true => soon,
            false => now.saturating_add(AGAIN_MS),
        })
    }
}

/// When the reader last found nothing to read. The time a key was pressed is
/// not known, but it was no earlier than that, however late it is read.
#[derive(Debug)]
pub(super) struct Looked(Instant);

impl Default for Looked {
    /// It has not looked yet: the first key was pressed no earlier than now.
    fn default() -> Self {
        Looked(Instant::now())
    }
}

impl Looked {
    /// Nothing lay ready at `at`.
    pub fn nothing(&mut self, at: Instant) {
        self.0 = at;
    }

    /// The earliest a key read at `at` can have been pressed.
    pub fn from(&self, at: Instant) -> Instant {
        self.0.min(at)
    }
}

impl Reader {
    /// What the loop did since the last event, before this one is judged:
    /// it closed the agent list or moved it, refused a line of mail, opened
    /// the pager, or wrote the prompt. The keyboard then knows of them.
    pub(super) fn follow(&mut self) {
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
        if self.shared.take_paged() {
            self.paging = true;
        }
        if let Some(text) = self.shared.take_loaded() {
            self.put_in(&text);
        }
        self.tell_prompt();
    }

    /// Whether a screen over the session has the keys.
    fn screens(&self) -> bool {
        let opened = self.paging || self.pick.mode == Mode::Open;
        opened || self.shared.login() != 0 || self.shared.screen()
    }

    /// Whether one has them, or a selection has this key.
    fn covered(&self, key: &KeyEvent) -> bool {
        self.screens() || (ctrl(key, 'c') && self.shared.picked())
    }

    /// The event for the box, when the box has the keyboard; and `ctrl+g`,
    /// which gives it one way or the other. None: it goes on.
    pub(super) fn for_the_box(&mut self, event: &Event, at: Instant) -> Option<Vec<Input>> {
        let key = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => *key,
            Event::Paste(_) => {
                if !self.screens() {
                    self.shared.put();
                }
                return None;
            }
            _ => return None,
        };
        let from = self.looked.from(at);
        let (toggles, over) = (ctrl(&key, 'g'), self.covered(&key));
        let from = self.shared.board_at(from, |_, now| now);
        let goes = self.shared.board_at(at, |keys, to| {
            keys.press(Press {
                from,
                to,
                toggles,
                enter: key.code == KeyCode::Enter && key.modifiers.is_empty(),
                over,
            })
        });
        match goes {
            Goes::Prompt => None,
            Goes::Dropped => {
                let draft = !self.draft.text().is_empty();
                let say = draft.then_some(Input::File(super::words::Said::Doubled));
                Some(say.into_iter().collect())
            }
            Goes::Taken | Goes::Given => Some(vec![Input::Keyboard]),
            Goes::Late => Some(vec![Input::File(super::words::Said::Late)]),
            // The whole request, in the pager.
            Goes::Box(_) if ctrl(&key, 'o') => {
                self.paging = true;
                Some(vec![Input::Page(super::Page::Open)])
            }
            Goes::Box(front) => {
                let key = super::pick::decide(&key, self.shared.typing());
                Some(key.map(|key| Input::Box(front, key)).into_iter().collect())
            }
        }
    }

    /// Tell the keyboard how the prompt stands after an event.
    pub(super) fn tell_prompt(&self) {
        let list = self.mailing || self.pick.mode != Mode::Off || self.shared.rewinding();
        let text = !self.draft.text().is_empty();
        self.shared.board(|keys, _| keys.prompt(text, list));
    }
}

/// These inputs, and before a command among them how many keys there were as
/// it was read: the box it opens is asked for as long as none follows. The
/// loop may come to it late, when more were read.
pub(super) fn stamped(inputs: Vec<Input>, shared: &Shared) -> Vec<Input> {
    let command = |input: &Input| asks(input) || matches!(input, Input::Menu(_));
    let keys = inputs.iter().any(command).then(|| shared.counted());
    (keys.map(Input::Commanded).into_iter())
        .chain(inputs)
        .collect()
}

/// Whether the reader waits for the loop after this input: the next event is
/// judged by what then stands. It answers a box, it may ask for one, or the
/// loop alone knows what it opens or closes: a press, a key of the agent list
/// (#1770), of the prompts to rewind to (#1769) or of the sign-in, the end of
/// a selection.
///
/// The wait is a count, so it is exact only in pairs: the reader counts each
/// of these as it sends it ([`Shared::ask_menu`]), and `Present::input` alone
/// says that one is done, once for each it is given.
pub(crate) fn waited(input: &Input) -> bool {
    match input {
        Input::Click { .. } | Input::Pick(_) | Input::Rewind(_) => true,
        // These can write the prompt.
        Input::Menu(key) => writes(key),
        Input::Login(_) | Input::Entered(_) | Input::Release | Input::Unpick => true,
        _ => asks(input),
    }
}

/// Whether a key of the command list may write the prompt or run a command.
fn writes(key: &Slash) -> bool {
    use writfold_harness_view::list::Key;
    matches!(
        key,
        Slash::Tab | Slash::Lower | Slash::Higher | Slash::List(Key::Enter)
    )
}

/// Whether this input answers a box or may ask for one.
fn asks(input: &Input) -> bool {
    match input {
        Input::Box(..) | Input::Mode | Input::Screen(super::ScreenKey::Take) => true,
        Input::Submit(line) => line.starts_with('/'),
        _ => false,
    }
}
