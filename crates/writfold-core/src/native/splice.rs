//! One exact edit (#455, `proofs/Calculus/Splice.lean`): replace the single
//! occurrence of `before` in a file's current bytes by `after`, only when
//! this session read the file at exactly these bytes and no write was
//! recorded since. The kernel builds the resulting bytes; reading the file,
//! hashing it, keeping the write generation and writing the result are the
//! host's (tested).
//!
//! Laws (each a theorem in `Calculus.Splice`, linked by `apply_implements`):
//! - `unique_exact`: an edit applies only when `before` is non-empty and
//!   occurs exactly once (overlapping occurrences count).
//! - `complement_unchanged`: the result is the bytes before the occurrence,
//!   then `after`, then the bytes after it; nothing else moves.
//! - `refuse_identity`: a refused edit leaves the file's bytes as they were.
//! - `stale_refused`: an edit is refused unless the session's read has the
//!   file's present digest (both non-empty) and present write generation,
//!   so an earlier read cannot be replayed after a write, even one that
//!   restored the same bytes.
//!
//! Several replacements as one edit, and a new file (#535), are in
//! [`batch`].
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

/// The kernel's answer: the file's new bytes, or why not.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Splice {
    Applied(Vec<u8>),
    Refused(Balk),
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

/// Replace the one occurrence of `before` in `text` by `after`.
pub fn apply(
    text: &[u8],
    before: &[u8],
    after: &[u8],
    seen: Option<&[u8]>,
    seen_generation: u64,
    now: &[u8],
    generation: u64,
) -> Splice {
    if let Some(why) = fresh(seen, seen_generation, now, generation) {
        return Splice::Refused(why);
    }
    if before.is_empty() {
        return Splice::Refused(Balk::Empty);
    }
    if after.len() > usize::MAX - text.len() {
        return Splice::Refused(Balk::Size);
    }
    match locate(text, before) {
        Hits::Absent => Splice::Refused(Balk::Absent),
        Hits::Many => Splice::Refused(Balk::Ambiguous),
        Hits::One(at) => {
            let out = copy(Vec::new(), text, 0, at);
            let out = copy(out, after, 0, after.len());
            Splice::Applied(copy(out, text, at + before.len(), text.len()))
        }
    }
}

pub mod batch;

#[cfg(test)]
mod tests;
