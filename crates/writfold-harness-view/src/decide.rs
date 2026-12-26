//! The decision box (#551, #966): the requests that wait for the operator,
//! a tab each, in the live region in place of the prompt band.
//!
//! A pure reducer, `(Box, Key, requests) -> (Box, replies)`. Moving,
//! scrolling, ticking, typing and changing tabs return no reply, and the
//! engine has no event for them, so the box changes what the operator sees
//! and nothing any agent sees. A reply names the request it was made on and
//! the digest of the call that was shown for it.
//!
//! A box that opened with one request replies at once. One that opened with
//! several keeps each answer in its tab and replies from the Review tab.
//!
//! No key answers what was not read. A box takes keys from [`ARM_MS`] after
//! its first frame and [`QUIET_MS`] after the last key typed into the
//! prompt (#970); a tab that opens takes none until it was drawn, and one
//! that opened by itself, or for the first time, until [`ARM_MS`] after
//! that. A permission opens on **No**. A command is never cut: a long one
//! scrolls, and Yes acts once its last row was shown.
//!
//! A letter that is no key of an armed box is dropped, never sent to the
//! prompt behind it: a word that holds `y` or `1` must not answer. The last
//! row counts them and names `ctrl+g`, which gives the keyboard back to the
//! prompt until the operator pauses again (#1504).
//!
//! An Enter that follows typed or pasted text answers nothing: the prompt
//! held a draft when the box opened, got text under it, or a letter was
//! dropped. An arrow, a key of the box or a click lifts that; Esc always
//! works (#1608).
use crate::scene::AskRow;
use writfold_harness::{event::Answer, id::RequestId, question::Choice};

mod draft;
mod facts;
mod foot;
mod keys;
mod letters;
mod paint;
mod permission;
mod query;
mod review;
mod tabs;
mod text;
mod whole;
pub use draft::Draft;
pub use foot::{Deciding, Enter};
pub use paint::Painted;
pub use text::{command_lines, command_rows, escape};
pub use whole::{command_seen, whole};

/// How long after its first frame a box, or a tab, starts taking keys.
pub const ARM_MS: u64 = 300;
/// How long the operator has not typed into the prompt before a box that
/// opens takes the keyboard (#970).
pub const QUIET_MS: u64 = 1_000;
/// The fewest rows of a command that show at once; a taller screen shows more.
pub const WINDOW: usize = 6;
/// How many leading words a session answer covers to begin with.
pub const FIRST_WORDS: usize = 2;

/// A key the box takes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Key {
    Up,
    Down,
    /// The next rows of a long command, or the ones before.
    PageDown,
    PageUp,
    /// One notch of the wheel over a long command: `true` down.
    Wheel(bool),
    /// `←`: the tab to the left.
    Left,
    /// `→`: the tab to the right.
    Right,
    /// Tab: the next tab, also while words are typed.
    Next,
    /// Shift+Tab: the tab before.
    Prev,
    /// A digit: that choice, or that checkbox.
    Digit(u8),
    Enter,
    /// The safe answer: no, dismissed, or back from Review.
    Esc,
    /// `y`: yes, as its row reads.
    Yes,
    /// `n`: no.
    No,
    /// `o`: to the typed words.
    Other,
    /// A letter typed, or Space.
    Char(char),
    Backspace,
    /// `[`: a session answer covers one word fewer.
    Shorter,
    /// `]`: one word more.
    Longer,
    /// A press on a row: focus it, or confirm it if focused.
    Click(usize),
    /// `ctrl+g`: the keyboard goes back to the prompt.
    Back,
}

/// What the operator answered, naming the request it was made on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reply {
    pub request: RequestId,
    pub answer: Answer,
    /// How many leading words a session answer covers.
    pub words: usize,
    /// Show the folders offered, read-only, until the session ends (#981).
    pub folders: bool,
    /// What was typed with a refusal.
    pub said: Option<String>,
    /// For a question (#549): what was chosen. `answer` and `words` are
    /// then not used.
    pub choice: Option<Choice>,
    /// The digest of the call the box showed.
    pub digest: String,
}

/// The tab that is open.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tab {
    Request(RequestId),
    Review,
}

/// The box's state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Box {
    pub open: Tab,
    /// One per request, in queue order.
    pub drafts: Vec<Draft>,
    /// Opened with several: answers are kept and sent from Review.
    pub keeping: bool,
    /// The focused row of Review.
    pub review_focus: usize,
    /// The prompt held a draft when the box opened: a letter or a digit
    /// only moves the focus.
    pub held: bool,
    /// No colour: the open tab is bracketed.
    pub bare: bool,
    /// The terminal's rows, when known: a tall box drops its blank rows.
    pub height: Option<usize>,
    /// The open goal's words, which a claim's box names.
    pub goal: Option<String>,
    review_scroll: usize,
    /// The last row Review can scroll to.
    review_max: usize,
    review_window: usize,
    review_end: bool,
    review_seen: bool,
    began: Option<u64>,
    typed_at: Option<u64>,
    armed: bool,
    /// Letters dropped since the last key the box acted on.
    dropped: usize,
    /// Text was typed or pasted and no key has chosen since: Enter does not
    /// answer (#1608).
    stray: bool,
    /// The keyboard was given back: the quiet time starts at the next tick.
    given_back: bool,
    drawn_at: Option<u64>,
    /// The open tab also waits [`ARM_MS`] after it is drawn.
    wait: bool,
    now: u64,
}

impl Box {
    /// A box for these requests (at least one), not yet seen: it takes no
    /// key. `held`: the prompt holds a draft.
    pub fn new(asks: &[AskRow], held: bool) -> Self {
        let drafts: Vec<Draft> = asks.iter().map(Draft::new).collect();
        let open = drafts
            .first()
            .map_or(Tab::Review, |draft| Tab::Request(draft.request));
        Box {
            open,
            keeping: drafts.len() > 1,
            drafts,
            review_focus: 0,
            held,
            bare: false,
            height: None,
            goal: None,
            review_scroll: 0,
            review_max: 0,
            review_window: 0,
            review_end: false,
            review_seen: false,
            began: None,
            typed_at: None,
            armed: false,
            dropped: 0,
            stray: held,
            given_back: false,
            drawn_at: None,
            wait: true,
            now: 0,
        }
    }

    /// The draft of the open tab; none on Review.
    pub fn draft(&self) -> Option<&Draft> {
        match self.open {
            Tab::Request(id) => self.drafts.iter().find(|draft| draft.request == id),
            Tab::Review => None,
        }
    }

    fn draft_mut(&mut self) -> Option<&mut Draft> {
        match self.open {
            Tab::Request(id) => self.drafts.iter_mut().find(|draft| draft.request == id),
            Tab::Review => None,
        }
    }

    /// The request the open tab is about.
    pub fn asked<'a>(&self, asks: &'a [AskRow]) -> Option<&'a AskRow> {
        let id = self.draft()?.request;
        asks.iter().find(|ask| ask.request == id)
    }

    /// A tick: the time now, and whether a frame with this box was drawn.
    pub fn tick(&mut self, now_ms: u64, drawn: bool) {
        self.now = now_ms;
        if drawn {
            self.began.get_or_insert(now_ms);
            self.drawn_at.get_or_insert(now_ms);
            match self.open {
                Tab::Review => self.review_seen = true,
                Tab::Request(_) => {
                    if let Some(draft) = self.draft_mut() {
                        draft.seen = true;
                        draft.new = false;
                    }
                }
            }
        }
        if std::mem::take(&mut self.given_back) {
            self.typed_at = self.typed_at.max(Some(now_ms));
        }
        let shown = (self.began).is_some_and(|at| now_ms >= at.saturating_add(ARM_MS));
        let quiet = (self.typed_at).is_none_or(|at| now_ms >= at.saturating_add(QUIET_MS));
        self.armed = self.armed || (shown && quiet);
    }

    /// The prompt got text while the box stood: Enter does not answer until
    /// a key says which answer is meant.
    pub fn stray(&mut self) {
        self.stray = true;
    }

    /// A key went to the prompt: a box not yet armed waits longer.
    pub fn typed_into_prompt(&mut self, now_ms: u64) {
        if !self.armed {
            self.typed_at = self.typed_at.max(Some(now_ms));
        }
    }

    /// Whether the box has the keyboard yet.
    pub fn armed(&self) -> bool {
        self.armed
    }

    /// Whether the open tab takes keys that answer.
    pub fn live(&self) -> bool {
        let ripe = |at: u64| !self.wait || self.now >= at.saturating_add(ARM_MS);
        self.armed && self.drawn_at.is_some_and(ripe)
    }

    /// Open `tab`. `alone`: it opened by itself, not by the operator's key.
    fn move_to(&mut self, tab: Tab, alone: bool) {
        self.open = tab;
        self.drawn_at = None;
        self.wait = alone
            || !match tab {
                Tab::Review => self.review_seen,
                Tab::Request(_) => self.draft().is_some_and(|draft| draft.seen),
            };
        (self.review_scroll, self.review_end, self.review_focus) = (0, false, 0);
    }

    /// The first request from place `from` on, going round, with no answer.
    fn next_open(&self, from: usize) -> Option<RequestId> {
        let after = self.drafts.iter().skip(from);
        let before = self.drafts.iter().take(from);
        (after.chain(before))
            .find(|draft| draft.kept.is_none() && !draft.sent)
            .map(|draft| draft.request)
    }

    /// Take no answer again until the next frame was looked at.
    pub(super) fn rearm(&mut self) {
        (self.drawn_at, self.wait) = (None, true);
    }

    /// Page the command. A page that brings its last row answers nothing by
    /// itself, and no key does until that frame is [`ARM_MS`] old (#1309).
    fn page(&mut self, on: bool) {
        if self.draft_mut().is_some_and(|draft| draft.paged(on)) {
            self.rearm();
        }
    }

    /// The wheel over a long command: a few rows on, or back.
    fn roll(&mut self, down: bool) {
        if self.draft_mut().is_some_and(|draft| draft.rolled(down)) {
            self.rearm();
        }
    }

    /// Whether the open tab's command is longer than its window: the wheel
    /// is then the command's.
    pub fn long(&self) -> bool {
        match self.draft() {
            Some(draft) => draft.total > draft.window,
            None => self.review_max > 0,
        }
    }

    /// Move Review by `rows`, as [`Self::page`].
    fn page_review(&mut self, down: bool, rows: usize) {
        let to = match down {
            true => self.review_scroll.saturating_add(rows),
            false => self.review_scroll.saturating_sub(rows),
        };
        self.review_scroll = to.min(self.review_max);
        if !self.review_end && self.review_scroll == self.review_max {
            self.review_end = true;
            self.rearm();
        }
    }

    /// Follow the queue: a new request gets a tab at the right, one that is
    /// gone loses its tab and its kept answer. The open tab changes only
    /// when its own request is gone.
    pub fn sync(&mut self, asks: &[AskRow]) {
        let place = |id: RequestId| asks.iter().position(|ask| ask.request == id);
        // How many of the requests before the open one are still there.
        let (mut from, mut sent) = (0, false);
        if let Tab::Request(open) = self.open
            && place(open).is_none()
        {
            let before = self.drafts.iter().take_while(|draft| draft.request != open);
            from = before.filter(|d| place(d.request).is_some()).count();
            sent = self.draft().is_some_and(|draft| draft.sent);
        }
        let mut old = std::mem::take(&mut self.drafts);
        self.drafts = (asks.iter())
            .map(
                |ask| match old.iter().position(|d| d.request == ask.request) {
                    Some(at) => old.swap_remove(at),
                    None => {
                        let mut draft = Draft::new(ask);
                        draft.new = true;
                        draft
                    }
                },
            )
            .collect();
        // What arrives before the box takes a key opened it too.
        if !self.armed {
            self.keeping |= self.drafts.len() > 1;
            self.drafts.iter_mut().for_each(|draft| draft.new = false);
        }
        let gone = match self.open {
            Tab::Request(id) => place(id).is_none(),
            Tab::Review => self.drafts.iter().all(|draft| draft.kept.is_none()),
        };
        if !gone {
            return;
        }
        // Sent from a box that sends at once, or all sent from Review: the
        // box begins again on what waits.
        if sent || self.open == Tab::Review {
            self.keeping = self.drafts.len() > 1;
        }
        let first = self.drafts.first().map(|draft| draft.request);
        match self.next_open(from) {
            Some(id) => self.move_to(Tab::Request(id), true),
            None if self.keeping => self.move_to(Tab::Review, true),
            None => {
                if let Some(id) = first {
                    self.move_to(Tab::Request(id), true);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
