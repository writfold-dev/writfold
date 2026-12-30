//! Several replacements as one all-or-nothing edit, and a new file (#535,
//! #1584, `proofs/Calculus/Splice.lean`). Reading the file, hashing it,
//! keeping the agent's view and write generation, and writing the result
//! are the host's (tested).
//!
//! Laws (each a theorem in `Calculus.Splice`, linked by
//! `apply_all_implements` and `create_implements`):
//! - `view_is_current`, `stale_never_applies`, `lost_never_applies`,
//!   `lost_says_lost`, `no_digest_never_applies`, `no_view_as_current`:
//!   an agent with a view edits only that file; a lost view or a missing
//!   digest is always refused; no view is answered as a current view.
//! - `all_or_nothing`, `each_unique_exact`, `complement_unchanged_all`,
//!   `removed_is_named`, `order_is_written`, `empty_batch_refused`: each
//!   `before` is non-empty and occurs exactly once in the bytes it is
//!   applied to, only those bytes move, and a refusal leaves the file.
//! - `create_needs_absent`, `create_exact`: a create never overwrites, and
//!   the new file's bytes are exactly `after`.
use super::{Balk, Hits, View, copy, current, locate};
use alloc::vec::Vec;

/// One replacement.
#[derive(Clone, Debug)]
pub struct Replace {
    pub before: Vec<u8>,
    pub after: Vec<u8>,
}

/// A batch's answer: the file's new bytes, or why not and at which
/// replacement (0-based; 0 for a refusal before any).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Edited {
    Applied(Vec<u8>),
    Refused(Balk, usize),
}

/// One replacement's answer.
enum Stepped {
    Done(Vec<u8>),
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

/// One replacement of the single occurrence.
fn step(text: &[u8], edit: &Replace) -> Stepped {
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
            let end = at.saturating_add(edit.before.len());
            let head = copy(Vec::new(), text, 0, at);
            let mid = copy(head, &edit.after, 0, edit.after.len());
            let new_text = copy(mid, text, end, text.len());
            Stepped::Done(new_text)
        }
    }
}

/// Several replacements as one edit, in the order written.
pub fn apply_all(
    text: &[u8],
    edits: &[Replace],
    view: View<'_>,
    now: &[u8],
    generation: u64,
) -> Edited {
    if let Some(why) = current(view, now, generation) {
        return Edited::Refused(why, 0);
    }
    if edits.is_empty() {
        return Edited::Refused(Balk::Nothing, 0);
    }
    let mut bytes = copy(Vec::new(), text, 0, text.len());
    let mut n = 0;
    while n < edits.len() {
        match step(&bytes, &edits[n]) {
            Stepped::Done(next) => bytes = next,
            Stepped::Balked(why) => return Edited::Refused(why, n),
        }
        n += 1;
    }
    Edited::Applied(bytes)
}

#[cfg(test)]
mod tests;
