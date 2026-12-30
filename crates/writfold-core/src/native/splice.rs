//! The occurrence search and view check an edit stands on (#455, #1584,
//! `proofs/Calculus/Splice.lean`). The edit itself, one or several
//! replacements and a new file, is [`batch`] (#535, #1584); each helper
//! here is proved inside its `apply_all_implements` (`splice_occurs_spec`,
//! `splice_locate_spec`, `splice_copy_spec`, `splice_current_spec`).
//! `current` is the first refusal: a file whose present digest could not be
//! taken is refused whatever the view, a lost view is refused, a held view
//! must have the file's present digest and write generation, and no view is
//! no refusal.
use crate::bytes;
use alloc::vec::Vec;

/// Why an edit was refused, in the order the kernel checks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Balk {
    /// The view was of other bytes or an earlier write generation, or the
    /// file's present digest could not be taken.
    Stale,
    /// The harness is not sure what the agent holds (resume, rewind, or
    /// unreadable record).
    Lost,
    /// `before` is empty.
    Empty,
    /// The result would not fit in memory.
    Size,
    /// `before` does not occur.
    Absent,
    /// `before` occurs more than once.
    Ambiguous,
    /// A batch with no replacement in it (#535).
    Nothing,
}

/// What the harness holds of an agent's view of a file (#1584).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum View<'a> {
    /// The harness has told this agent nothing about the file.
    None,
    /// The harness is not sure what the agent holds.
    Lost,
    /// The file the agent was told about: its digest and write generation.
    Had { digest: &'a [u8], generation: u64 },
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
/// than overflow a full vector, which [`batch::apply_all`]'s size check
/// rules out.
pub fn copy(out: Vec<u8>, src: &[u8], from: usize, to: usize) -> Vec<u8> {
    let mut out = out;
    let mut i = from;
    while i < to && i < src.len() && out.len() < usize::MAX {
        out.push(src[i]);
        i += 1;
    }
    out
}

/// Whether the edit may go on: `now` is the file's present digest (empty
/// when it could not be taken) and `generation` its write generation. A
/// file with no digest is refused whatever the view. A lost view is
/// refused. A view that is held must be of the present file. No view is no
/// refusal.
pub fn current(view: View<'_>, now: &[u8], generation: u64) -> Option<Balk> {
    if now.is_empty() {
        return Some(Balk::Stale);
    }
    match view {
        View::None => None,
        View::Lost => Some(Balk::Lost),
        View::Had {
            digest,
            generation: seen_generation,
        } => {
            if !bytes::same(digest, now) || seen_generation != generation {
                Some(Balk::Stale)
            } else {
                None
            }
        }
    }
}

pub mod batch;

#[cfg(test)]
mod tests;
