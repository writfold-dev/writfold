//! The occurrence search and freshness check an edit stands on (#455,
//! `proofs/Calculus/Splice.lean`). The edit itself, one or several
//! replacements within the bytes a session read, and a new file, is
//! [`batch`] (#535); each helper here is proved inside its
//! `apply_all_implements` (`splice_occurs_spec`, `splice_locate_spec`,
//! `splice_copy_spec`, `splice_fresh_spec`). `fresh` is the first refusal:
//! an edit is refused unless the session's read has the file's present
//! digest (both non-empty) and present write generation, so an earlier
//! read cannot be replayed after a write, even one that restored the same
//! bytes.
use crate::bytes;
use alloc::vec::Vec;

/// Why an edit was refused, in the order the kernel checks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Balk {
    /// This session has no recorded read of the file.
    Unread,
    /// The read was of other bytes or an earlier write generation.
    Stale,
    /// `before` is empty.
    Empty,
    /// The result would not fit in memory.
    Size,
    /// `before` does not occur.
    Absent,
    /// `before` occurs more than once.
    Ambiguous,
    /// `before` occurs once but not wholly within the bytes this session
    /// read (#535).
    Outside,
    /// A batch with no replacement in it (#535).
    Nothing,
}

/// Where `before` occurs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Hits {
    Absent,
    One(usize),
    Many,
}

/// Whether `before` occurs in `text` starting at `at`.
pub fn occurs(text: &[u8], before: &[u8], at: usize) -> bool {
    if at > text.len() || before.len() > text.len() - at {
        return false;
    }
    let mut i = 0;
    while i < before.len() {
        if text[at + i] != before[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// The first position of `before` in `text`, and whether there is another.
pub fn locate(text: &[u8], before: &[u8]) -> Hits {
    let mut first = Hits::Absent;
    let mut at = 0;
    while at < text.len() {
        if occurs(text, before, at) {
            match first {
                Hits::Absent => first = Hits::One(at),
                Hits::One(_) | Hits::Many => return Hits::Many,
            }
        }
        at += 1;
    }
    first
}

/// `out` followed by `src[from..to]` (clamped to `src`). It stops rather
/// than overflow a full vector, which [`apply`]'s size check rules out.
pub fn copy(out: Vec<u8>, src: &[u8], from: usize, to: usize) -> Vec<u8> {
    let mut out = out;
    let mut i = from;
    while i < to && i < src.len() && out.len() < usize::MAX {
        out.push(src[i]);
        i += 1;
    }
    out
}

/// Whether the session's read is of the present file: equal, non-empty
/// digests and the same write generation.
pub fn fresh(
    seen: Option<&[u8]>,
    seen_generation: u64,
    now: &[u8],
    generation: u64,
) -> Option<Balk> {
    let Some(digest) = seen else {
        return Some(Balk::Unread);
    };
    if digest.is_empty()
        || now.is_empty()
        || !bytes::same(digest, now)
        || seen_generation != generation
    {
        return Some(Balk::Stale);
    }
    None
}

pub mod batch;

#[cfg(test)]
mod tests;
