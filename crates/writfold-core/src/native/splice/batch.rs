//! Several replacements as one all-or-nothing edit, within what the session
//! read, and a new file (#535, `proofs/Calculus/Splice.lean`). Reading the
//! file, hashing it, keeping the write generation and the flags of which
//! bytes a read returned, and writing the result are the host's (tested).
//!
//! The session's read is one flag byte (`1` read) per byte of the file. A
//! partial read licenses only the lines it returned: an occurrence must lie
//! wholly within flagged bytes, and the bytes a replacement writes are
//! flagged, since the session wrote them.
//!
//! Laws (each a theorem in `Calculus.Splice`, linked by
//! `apply_all_implements` and `create_implements`):
//! - `all_or_nothing`: the file changes only if every replacement applied,
//!   in order; a refusal leaves its bytes as they were.
//! - `each_unique_exact`: each `before` is non-empty and occurs exactly
//!   once in the bytes it is applied to (the bytes the earlier ones left).
//! - `order_is_written`: replacements apply in the order written, so an
//!   earlier one that makes a later `before` occur twice refuses the whole
//!   edit at the later one.
//! - `within_read`, `outside_refused`: an occurrence not wholly within the
//!   returned bytes is refused.
//! - `create_needs_absent`, `create_exact`: a create never overwrites, and
//!   the new file's bytes are exactly `after`.
use super::{Balk, Hits, copy, fresh, locate};
use alloc::vec::Vec;

/// One replacement.
#[derive(Clone, Debug)]
pub struct Replace {
    pub before: Vec<u8>,
    pub after: Vec<u8>,
}

/// A batch's answer: the file's new bytes and read flags, or why not and at
/// which replacement (0-based; 0 for a refusal before any).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Edited {
    Applied(Vec<u8>, Vec<u8>),
    Refused(Balk, usize),
}

/// One replacement's answer.
enum Stepped {
    Done(Vec<u8>, Vec<u8>),
    Balked(Balk),
}

/// What a create answers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Made {
    Created(Vec<u8>),
    Exists,
}

/// A new file: only when nothing is at the path; its bytes are `after`.
pub fn create(present: bool, after: &[u8]) -> Made {
    if present {
        Made::Exists
    } else {
        Made::Created(copy(Vec::new(), after, 0, after.len()))
    }
}

/// Whether the flags `known[at..at + n]` are all `1`.
pub fn all_known(known: &[u8], at: usize, n: usize) -> bool {
    if at > known.len() || n > known.len() - at {
        return false;
    }
    let mut i = 0;
    while i < n {
        if known[at + i] != 1 {
            return false;
        }
        i += 1;
    }
    true
}

/// One replacement, with the flags that go with it.
fn step(text: &[u8], known: &[u8], edit: &Replace) -> Stepped {
    if edit.before.is_empty() {
        return Stepped::Balked(Balk::Empty);
    }
    if edit.after.len() > usize::MAX.saturating_sub(text.len()) {
        return Stepped::Balked(Balk::Size);
    }
    match locate(text, &edit.before) {
        Hits::Absent => Stepped::Balked(Balk::Absent),
        Hits::Many => Stepped::Balked(Balk::Ambiguous),
        Hits::One(at) => {
            if !all_known(known, at, edit.before.len()) {
                return Stepped::Balked(Balk::Outside);
            }
            let end = at.saturating_add(edit.before.len());
            let head = copy(Vec::new(), text, 0, at);
            let mid = copy(head, &edit.after, 0, edit.after.len());
            let new_text = copy(mid, text, end, text.len());
            let flags_head = copy(Vec::new(), known, 0, at);
            let ones = alloc::vec![1u8; edit.after.len()];
            let flags_mid = copy(flags_head, &ones, 0, edit.after.len());
            let new_known = copy(flags_mid, known, end, known.len());
            Stepped::Done(new_text, new_known)
        }
    }
}

/// Several replacements as one edit, in the order written.
pub fn apply_all(
    text: &[u8],
    known: &[u8],
    edits: &[Replace],
    seen: Option<&[u8]>,
    seen_generation: u64,
    now: &[u8],
    generation: u64,
) -> Edited {
    if let Some(why) = fresh(seen, seen_generation, now, generation) {
        return Edited::Refused(why, 0);
    }
    if known.len() != text.len() {
        return Edited::Refused(Balk::Stale, 0);
    }
    if edits.is_empty() {
        return Edited::Refused(Balk::Nothing, 0);
    }
    let mut bytes = copy(Vec::new(), text, 0, text.len());
    let mut flags = copy(Vec::new(), known, 0, known.len());
    let mut n = 0;
    while n < edits.len() {
        match step(&bytes, &flags, &edits[n]) {
            Stepped::Done(next, next_flags) => {
                bytes = next;
                flags = next_flags;
            }
            Stepped::Balked(why) => return Edited::Refused(why, n),
        }
        n += 1;
    }
    Edited::Applied(bytes, flags)
}

#[cfg(test)]
mod tests;
