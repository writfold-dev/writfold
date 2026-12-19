//! What a direct read's result may claim (#468,
//! `proofs/Calculus/Cover.lean`): its coverage, computed from the proved
//! byte extent, and whether it can witness a `saw:` requirement. The
//! trailer's text (`# coverage=… left=… source=… record=…`) is rendered
//! by the host from these answers (tested).
//!
//! Laws (each a theorem in `Calculus.Cover`, linked by
//! `cover_implements` and `saw_implements`):
//! - `gap_stays_gap`: a reply that is not exactly the selected bytes
//!   covers `Unknown`, never a part or the whole.
//! - `range_never_whole`: a range that does not start at byte zero and end
//!   at the file's size never claims the whole file.
//! - `left_exact`: a part names exactly the bytes left out.
//! - `search_complete_iff`, `search_never_saw` (#533): a search is `Complete`
//!   only when nothing was skipped or cut, and its result never meets a
//!   `saw:` requirement.
//! - `unknown_never_saw`, `unrecorded_never_saw`: a result whose coverage
//!   is unknown, or that has no record, never meets a `saw:` requirement;
//!   one that asks for the whole file needs `Whole`.
use super::read::{self, Range};

/// How much of its file a read's result covers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cover {
    Whole,
    /// Part of it, with how many bytes were left out.
    Partial(usize),
    Unknown,
}

/// The coverage of one read: `Unknown` unless the reply is exactly the
/// selected slice (`read::extent`).
pub fn cover(
    source: &[u8],
    wanted: Range,
    reported: Option<Range>,
    size: usize,
    text: &[u8],
) -> Cover {
    if !read::extent(source, wanted, reported, size, text) {
        return Cover::Unknown;
    }
    if wanted.begin == 0 && wanted.end == size {
        Cover::Whole
    } else {
        Cover::Partial(size - (wanted.end - wanted.begin))
    }
}

/// Whether a result can witness a `saw:` requirement.
pub fn saw(cover: Cover, recorded: bool, whole: bool) -> bool {
    if !recorded {
        return false;
    }
    match cover {
        Cover::Whole => true,
        Cover::Partial(_) => !whole,
        Cover::Unknown => false,
    }
}

/// What a search skipped, by reason, each a count of files (#533).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Skipped {
    pub too_large: u64,
    pub not_text: u64,
    pub unreadable: u64,
    pub ignored: u64,
}

/// How much of the searched roots a search's result covers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Found {
    Complete,
    Partial,
}

/// A search is complete only when no file was skipped for any reason and
/// no match was cut; otherwise it is partial, and the host prints the
/// counts it gave (`search_complete_iff`).
pub fn search_cover(skipped: &Skipped, cut: u64) -> Found {
    if skipped.too_large == 0
        && skipped.not_text == 0
        && skipped.unreadable == 0
        && skipped.ignored == 0
        && cut == 0
    {
        Found::Complete
    } else {
        Found::Partial
    }
}

/// Whether a search result witnesses a `saw:` requirement: never. Only a
/// read of the file does, and a search licenses no edit
/// (`search_never_saw`).
pub fn search_saw(_found: Found, _recorded: bool, _whole: bool) -> bool {
    false
}

/// How a child's turn ended, for its report (#527).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End {
    Settled,
    Unsettled,
    Held,
    Interrupted,
    /// Its requests ran out.
    Spent,
    /// The operator stopped it.
    Stopped,
}

/// What a spawn's result may claim about the child's work.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Standing {
    Complete,
    Unknown,
}

/// A report is `Complete` only when the child's turn ended `Settled`:
/// unsettled, held, interrupted, spent and stopped turns give `Unknown`
/// (`report_complete_iff_settled`).
pub fn report(end: End) -> Standing {
    match end {
        End::Settled => Standing::Complete,
        End::Unsettled | End::Held | End::Interrupted | End::Spent | End::Stopped => {
            Standing::Unknown
        }
    }
}

/// What a report's text keeps of its lines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kept {
    Whole,
    /// Cut at a line boundary: this many lines were left out, and the host
    /// retains them.
    Partial(u64),
}

/// A report of `total` lines of which `fit` whole lines fit the size limit
/// (the host measures that): whole if all fit, else cut at a line boundary
/// naming exactly how many lines were left (`report_cut_is_partial`).
pub fn report_cut(total: u64, fit: u64) -> Kept {
    if fit >= total {
        Kept::Whole
    } else {
        Kept::Partial(total - fit)
    }
}

#[cfg(test)]
mod tests;
