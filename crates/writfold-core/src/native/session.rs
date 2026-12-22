//! Whether a session may be opened from its journal (#849,
//! `proofs/Calculus/Session.lean`). The host takes the lock, reads the file
//! and says of each line that ends whether it parses; this answers. A line
//! counts when its newline is written: bytes after the last newline are a
//! line a crash cut short, never acknowledged, so no call left on them.
//! The lock itself, the parsing and cutting those bytes off are the host's
//! (tested; the lock's protocol is `spec/HarnessJournal.tla`).
//!
//! Laws (each a theorem in `Calculus.Session`, linked by
//! `session_opening_spec`):
//! - `held_never_opens`: a journal another process holds is refused.
//! - `damaged_never_opens`: a journal with a line that does not parse is
//!   refused.
//! - `damage_is_first`: the refusal names the first such line.
//! - `torn_opens_and_says_so`: a journal whose lines all parse and that ends
//!   in a cut line opens, and the answer says so.
//! - `open_is_whole`: a journal opened without a word is free, parses whole
//!   and has no cut line.

/// Whether a session opens.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Opening {
    /// Whole.
    Open,
    /// Without the line a crash cut short, which the host cuts off.
    Torn,
    /// Another process has it open.
    Held,
    /// The line at this index does not parse: the history is unknown.
    Damaged(usize),
}

/// The answer for a journal: whether each ended line parses, whether bytes
/// follow the last newline, and whether another process holds it.
pub fn opening(parsed: &[bool], tail: bool, held: bool) -> Opening {
    if held {
        return Opening::Held;
    }
    let mut i = 0;
    while i < parsed.len() {
        if !parsed[i] {
            return Opening::Damaged(i);
        }
        i += 1;
    }
    if tail { Opening::Torn } else { Opening::Open }
}

#[cfg(test)]
mod tests;
