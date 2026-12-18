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

#[cfg(test)]
mod tests;
