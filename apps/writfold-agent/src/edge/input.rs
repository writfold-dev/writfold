//! What arrives on the single screen queue (#1796): raw stamped terminal
//! events from the reader thread, decoded inputs handled synchronously on the
//! owner thread, names-thread rows/walks, and worker wakes.
use super::ScreenKey;
use crate::editor::Pastes;
use crate::full::Move;
use std::time::Instant;
use writfold_harness::intake::Merge;
use writfold_harness_view::list;
use writfold_harness_view::picker::Key as PickKey;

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
    /// Jump to previous user prompt (`[` / `Alt+Up`, #1908).
    PrevPrompt,
    /// Jump to next user prompt (`]` / `Alt+Down`, #1908).
    NextPrompt,
    /// Start search input on the pager's last row (`/`, #1802).
    SearchStart,
    /// Type a character into the pager search query (#1802).
    SearchChar(char),
    /// Delete one character from the pager search query (#1802).
    SearchBackspace,
    /// Keep current match and exit search typing (`Enter`, #1802).
    SearchEnter,
    /// Cancel search typing (`Esc`, #1802).
    SearchCancel,
    /// Next match (`n`, #1802).
    NextMatch,
    /// Previous match (`N`, #1802).
    PrevMatch,
}

/// The keys of the rewind list: Esc pressed twice on an empty prompt opens
/// it, and while it is open these are the only keys.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rewind {
    Open,
    Key(list::Key),
    Close,
}

/// What arrives on the queue or is produced by the owner's decoder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Input {
    /// A raw, stamped terminal event, standstill, or return from the reader
    /// thread (#1796). The reader decides nothing.
    Terminal(super::look::RawEvent),
    /// The prompt as it now stands, and the cursor's byte offset in it.
    Draft {
        text: String,
        cursor: usize,
        /// Its folded pastes: the same item, so no frame has one without
        /// the other.
        pastes: Pastes,
    },
    /// The operator sent a line: a command, or a prompt.
    Submit(String),
    /// The operator sent a prompt that begins with a paste: what it holds is
    /// never run as a command.
    Prompt(String),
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
    /// The message of mail being written, its cursor's byte offset, and its
    /// folded pastes (#1804).
    MailDraft {
        text: String,
        cursor: usize,
        pastes: Pastes,
    },
    /// What the file and skill lists and prompt diagnostics say (#1043, #1686).
    File(super::words::Said),
    /// A key of the box in front, which had the keyboard when it was pressed.
    Box(
        writfold_harness_view::keyboard::Front,
        writfold_harness_view::decide::Key,
    ),
    /// `ctrl+g`: the keyboard went to the box, or back to the prompt.
    Keyboard,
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
    /// it was read (#1143). `came_ms` is the earliest it could have been pressed.
    Click {
        column: u16,
        row: u16,
        at: Instant,
        came_ms: u64,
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
    /// The dedicated writer thread finished writing and flushing a frame (#1794).
    /// Must never mark `FrameClock` dirty (`FramesHaveCauses`).
    Wrote {
        frame_n: u64,
        now_ms: u64,
        top: Option<usize>,
        len: usize,
    },
    /// Something waits in a channel beside the queue ([`crate::wake`]).
    Wake,
}

/// An input is never merged (the reader sends every one as lossless); the
/// trait only lets the queue hold it.
impl Merge for Input {
    fn merge(&mut self, later: Self) {
        *self = later;
    }
}
