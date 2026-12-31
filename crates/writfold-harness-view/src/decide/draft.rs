//! What the box holds for one request: its focused row, what is ticked and
//! typed, how far its command was read, and the answer kept for Review.
use super::{FIRST_WORDS, Reply, WINDOW};

/// The rows one notch of the wheel moves a command.
const NOTCH: usize = 3;
use crate::scene::AskRow;
use writfold_harness::{event::Answer, id::RequestId, question::Choice};

/// One row of a tab that can hold the focus.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Row {
    /// An option of a question, counted from 0.
    Option(usize),
    Yes,
    No,
    /// The typed words: `Other`.
    Say,
    /// The checkbox "This command": wider than this call.
    Wider,
    /// The checkbox "These folders": wider than this call too (#981).
    Folders,
    /// The checkbox "Keep for sessions started in this folder" (#1314).
    KeepFolders,
}

/// Whether "this command for the session" is offered: the command is one
/// plain argv of at least two words, or, with no sandbox, any plain argv,
/// since the yes is for that command and no other (#1351).
pub fn wider(ask: &AskRow) -> bool {
    let least = if ask.detail.exact { 1 } else { FIRST_WORDS };
    (ask.argv.as_ref()).is_some_and(|argv| argv.len() >= least)
}

/// Whether a box ticked with Yes makes a session approval: of a command's
/// leading words, or of commits on the commit's branch.
pub fn lasting(ask: &AskRow) -> bool {
    wider(ask) || (ask.detail.commit.as_ref()).is_some_and(|commit| commit.branch.is_some())
}

/// The rows of a request's tab, in order.
pub fn rows(ask: &AskRow) -> Vec<Row> {
    if let Some(question) = &ask.question {
        let mut rows: Vec<Row> = (0..question.options.len()).map(Row::Option).collect();
        if question.typed {
            rows.push(Row::Say);
        }
        return rows;
    }
    let mut rows = vec![Row::Yes, Row::No, Row::Say];
    if lasting(ask) {
        rows.push(Row::Wider);
    }
    if offers_folders(ask) {
        rows.push(Row::Folders);
    }
    if offers_keep_folders(ask) {
        rows.push(Row::KeepFolders);
    }
    rows
}

/// Whether the box has something a yes can keep: folders to show
/// read-only or to work in (#1293), a site or a model for the operator's
/// lists, or a provider for this project (#1125).
pub fn offers_folders(ask: &AskRow) -> bool {
    !ask.detail.offered.is_empty()
        || !ask.detail.work.is_empty()
        || ask.site().is_some()
        || ask.model().is_some()
        || ask.send_provider().is_some()
}

/// Whether the box also offers "Keep for sessions started in this folder" (#1314).
pub fn offers_keep_folders(ask: &AskRow) -> bool {
    (!ask.detail.offered.is_empty() || !ask.detail.work.is_empty()) && ask.detail.work_meta.keepable
}

/// Whether this is the host's question whose yes widens what commands see
/// (#956).
pub fn grant(ask: &AskRow) -> bool {
    ask.question.as_ref().is_some_and(|question| question.grant)
}

/// Whether this is the model's claim that the goal is reached: its yes,
/// the first option, takes two keys, as a grant's does.
pub fn claim(ask: &AskRow) -> bool {
    ask.question.as_ref().is_some_and(|question| question.claim)
}

/// Whether one unconfirmed key must not approve this call: it runs outside
/// the sandbox, or it publishes.
pub fn careful(ask: &AskRow) -> bool {
    let rung = ask.detail.rung.as_str();
    rung.contains("no sandbox") || rung.contains("publish")
}

/// The state of one request's tab.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Draft {
    pub request: RequestId,
    pub focus: usize,
    /// How many leading words "This command" covers.
    pub words: usize,
    pub typed: String,
    /// The options ticked in a question that takes several, from 0.
    pub picked: Vec<usize>,
    /// "This command" is ticked.
    pub ticked: bool,
    /// "These folders" is ticked.
    pub folders: bool,
    /// "Keep for sessions started in this folder" is ticked (#1314).
    pub keep_folders: bool,
    pub scroll: usize,
    /// How many rows the command takes, as last laid out, and how many of
    /// them the screen has room for.
    pub(super) total: usize,
    pub(super) window: usize,
    /// The command's last row has been on screen.
    pub seen_end: bool,
    /// When showing a script-proposed `merge · change:N` box, whether the
    /// operator toggled `d` to view the full diff (#1865).
    pub show_diff: bool,
    /// The tab has been on screen.
    pub(super) seen: bool,
    /// The answer kept for Review.
    pub kept: Option<Reply>,
    /// The answer was sent; the engine has not closed the request yet.
    pub(super) sent: bool,
    /// Arrived while the box was open, and not opened yet.
    pub new: bool,
}

impl Draft {
    pub fn new(ask: &AskRow) -> Self {
        // A question starts on its first row; a permission on No, and so
        // does a grant (#956) and a claim, whose second option is their no.
        let no = match grant(ask) || claim(ask) {
            true => Some(1),
            false => rows(ask).iter().position(|row| *row == Row::No),
        };
        Draft {
            request: ask.request,
            focus: no.unwrap_or(0),
            words: FIRST_WORDS,
            typed: String::new(),
            picked: Vec::new(),
            // A branch's box comes where the mode asks once a branch
            // (#1297), so a yes keeps it unless it is unticked.
            ticked: (ask.detail.commit.as_ref()).is_some_and(|commit| commit.branch.is_some()),
            folders: false,
            keep_folders: false,
            scroll: 0,
            total: 0,
            window: WINDOW,
            seen_end: ask.question.is_some() || ask.detail.proposal().is_some(),
            show_diff: false,
            seen: false,
            kept: None,
            sent: false,
            new: false,
        }
    }

    /// Whether the answer was sent and the request still shows.
    pub fn sent(&self) -> bool {
        self.sent
    }

    /// The row in focus.
    pub fn row(&self, ask: &AskRow) -> Option<Row> {
        rows(ask).get(self.focus).copied()
    }

    /// Whether the focus is on the typed row, where letters are text.
    pub fn typing(&self, ask: &AskRow) -> bool {
        self.row(ask) == Some(Row::Say)
    }

    /// The command takes `total` rows and `window` of them show. Whether
    /// that brought its last row on screen for the first time.
    pub(super) fn laid(&mut self, total: usize, window: usize) -> bool {
        (self.total, self.window) = (total, window);
        self.scroll = self.scroll.min(total.saturating_sub(window));
        self.shown_to(self.scroll.saturating_add(window))
    }

    /// The command was on screen up to row `end`: as [`Self::laid`].
    pub(super) fn shown_to(&mut self, end: usize) -> bool {
        let first = !self.seen_end && end >= self.total;
        self.seen_end |= first;
        first
    }

    /// Show the next rows of the command, or the ones before: as
    /// [`Self::laid`].
    pub(super) fn paged(&mut self, on: bool) -> bool {
        let to = match on {
            true => self.scroll.saturating_add(self.window),
            false => self.scroll.saturating_sub(self.window),
        };
        self.scroll = to;
        self.laid(self.total, self.window)
    }

    /// [`Self::paged`] by the rows of a notch of the wheel.
    pub(super) fn rolled(&mut self, down: bool) -> bool {
        self.scroll = match down {
            true => self.scroll.saturating_add(NOTCH),
            false => self.scroll.saturating_sub(NOTCH),
        };
        self.laid(self.total, self.window)
    }

    /// Rows of the command below the window.
    pub(super) fn unshown(&self) -> usize {
        (self.total).saturating_sub(self.scroll.saturating_add(self.window))
    }

    pub(super) fn toggle_folders(&mut self) {
        self.folders = !self.folders;
        if !self.folders {
            self.keep_folders = false;
        }
    }

    pub(super) fn toggle_keep_folders(&mut self) {
        self.keep_folders = !self.keep_folders;
        if self.keep_folders {
            self.folders = true;
        }
    }

    pub(super) fn toggle(&mut self, index: usize) {
        match self.picked.binary_search(&index) {
            Ok(at) => {
                self.picked.remove(at);
            }
            Err(at) => self.picked.insert(at, index),
        }
    }

    /// The words of the command "This command" would cover.
    pub fn prefix(&self, ask: &AskRow) -> String {
        let Some(argv) = &ask.argv else {
            return String::new();
        };
        let take = self.words.clamp(FIRST_WORDS, argv.len().max(FIRST_WORDS));
        (argv.iter().take(take).cloned())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn reply(&self, ask: &AskRow, answer: Answer, said: Option<String>) -> Reply {
        let all = ask.argv.as_ref().map_or(0, Vec::len);
        Reply {
            request: self.request,
            answer,
            words: self.words.clamp(FIRST_WORDS, all.max(FIRST_WORDS)),
            folders: false,
            keep_folders: false,
            said,
            choice: None,
            digest: ask.detail.digest.clone(),
        }
    }

    /// Yes, as its row reads: once, or for the session when ticked.
    pub(super) fn yes(&self, ask: &AskRow) -> Reply {
        let answer = if self.ticked && lasting(ask) {
            Answer::Session
        } else {
            Answer::Once
        };
        let mut reply = self.reply(ask, answer, None);
        // The yes to the network is the session's, and names no words.
        if ask.detail.network {
            (reply.answer, reply.words) = (Answer::Session, 0);
        }
        reply.folders = self.folders && offers_folders(ask);
        reply.keep_folders = self.keep_folders && reply.folders && offers_keep_folders(ask);
        // A site kept is held for this session too, also where the file
        // cannot be written.
        if reply.folders && ask.site().is_some() {
            reply.answer = Answer::Session;
        }
        reply
    }

    /// How many boxes are ticked.
    pub(super) fn grants(&self, ask: &AskRow) -> usize {
        let folders = self.folders && offers_folders(ask);
        let kept = self.keep_folders && folders && offers_keep_folders(ask);
        // At most 3, so nothing saturates.
        usize::from(self.ticked && lasting(ask))
            .saturating_add(usize::from(folders))
            .saturating_add(usize::from(kept))
    }

    /// No. A tick is never sent with it.
    pub(super) fn no(&self, ask: &AskRow) -> Reply {
        self.reply(ask, Answer::Refuse, None)
    }

    /// Other: no, with the typed words; an empty Other is a plain No.
    pub(super) fn other(&self, ask: &AskRow) -> Reply {
        let said = self.typed.trim().to_owned();
        self.reply(ask, Answer::Refuse, (!said.is_empty()).then_some(said))
    }

    /// The answer to a question.
    pub(super) fn chose(&self, choice: Choice) -> Reply {
        Reply {
            request: self.request,
            answer: Answer::Refuse,
            words: 0,
            folders: false,
            keep_folders: false,
            said: None,
            choice: Some(choice),
            digest: String::new(),
        }
    }
}
