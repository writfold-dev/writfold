//! What a cut of the context is asked for and comes to (#457, #854).
use crate::event::Used;

/// What a cut would do now, as the model's adapter counted it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Weight {
    /// The items a cut would drop. The operator's prompts and what an
    /// earlier cut left stay, and are not counted.
    pub dropped: usize,
    /// How many of the newest items it would keep.
    pub keep: usize,
    /// Total characters of the items that would be dropped, for checking
    /// whether a forced cut at the second mark takes the stated size under
    /// that mark (#1588).
    pub dropped_chars: usize,
    /// Remaining characters of context room after the kept items, when the
    /// adapter knows its room, so a forced cut knows if owed rows fit (#1588).
    pub room_left: Option<usize>,
}

/// The summary the model wrote of the part a cut drops, or why there is
/// none. It is words of the model's: no ledger line, and never evidence.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Digest {
    pub text: Result<String, String>,
    /// What the provider reported for it; none when no request was sent.
    pub used: Option<Used>,
}

/// What cutting a conversation came to. The adapter plans it with the
/// proved `native::compact::plan`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cut {
    /// The first `dropped` items were dropped and `kept` remain, `prompts`
    /// of them the operator's prompts of the dropped part.
    Done {
        dropped: usize,
        kept: usize,
        prompts: usize,
    },
    /// A call is open: not between turns; nothing was cut.
    Open,
    /// The rows that must be put back do not fit; nothing was cut.
    Tiny,
    /// Some result has no call before it (not grouped); nothing was cut.
    Parted,
    /// The model cannot be cut; nothing was.
    Unsupported,
}

/// A cut that was made, for the screen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Compacted {
    /// The operator asked for it; else the context had grown to its limit.
    pub asked: bool,
    /// The cut happened inside a turn before its next request (#1588).
    pub inside: bool,
    pub dropped: usize,
    pub kept: usize,
    pub prompts: usize,
    /// Where the rows that were put back come from.
    pub rows: Vec<String>,
    /// The size of the summary in characters, or why there is none.
    pub summary: Result<usize, String>,
    /// The tokens the context held before, as last reported.
    pub was: Option<u64>,
    /// Estimated tokens appended since `was` when judged inside a turn (#1588).
    pub estimated: u64,
}
