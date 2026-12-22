//! The operator queue (#546, `proofs/Calculus/Asked.lean`). The engine holds
//! one queue of requests to the operator. These kernels decide where a
//! request goes, which answer takes a request and whose requests an agent's
//! end withdraws; the engine keeps the queue itself.
//!
//! Laws (each a theorem in `Calculus.Asked`, linked by `*_implements`):
//! - `answer_takes_only_the_named`: an answer takes the open request it
//!   names, wherever it stands, and only if it is one for the call that
//!   request was shown for; the others keep their order.
//! - `unnamed_answer_changes_nothing`: any other answer changes nothing.
//! - `front_is_stable`: raising onto a non-empty queue leaves its first
//!   request first.
//! - `taken_were_raised`, `waiting_in_raise_order`: in every trace, what an
//!   answer took was raised, and what waits is in the order it was raised.
//! - `one_answer`: a request is taken at most once; identities are never
//!   reused.
//! - `shape_bounds`: an `ask` call is well formed only within the bounds of `shape`.
//! - `answer_within_options`: a recorded choice names offered options (`pick_ok`,
//!   `count_ok`) or a typed answer where typing was offered (`typed_ok`).
//! - `withdraw_only_theirs`: withdrawing removes exactly one agent's
//!   requests and keeps the order of the rest.

/// The most options a question offers, and the fewest.
pub const MOST_OPTIONS: usize = 4;
pub const FEWEST_OPTIONS: usize = 2;
/// The longest question, option label (cells) and option line, and the
/// longest typed answer.
pub const MAX_QUESTION: usize = 300;
pub const MAX_LABEL: usize = 60;
pub const MAX_SAYS: usize = 160;

/// Whether an `ask` call is well formed (`shape_bounds`): two to four
/// options, labels distinct, none empty and none too long, option lines and
/// the question within their bounds. The host measures; a malformed call
/// is refused whole, never repaired.
pub fn shape(
    options: usize,
    distinct: bool,
    label_min: usize,
    label_max: usize,
    says_max: usize,
    question: usize,
) -> bool {
    if options < FEWEST_OPTIONS {
        return false;
    }
    options <= MOST_OPTIONS
        && distinct
        && label_min != 0
        && label_max <= MAX_LABEL
        && says_max <= MAX_SAYS
        && question != 0
        && question <= MAX_QUESTION
}

/// Whether option `pick` (counted from 1) may follow `previous` (0 for the
/// first) among `options`: in range and strictly after the last
/// (`answer_within_options`).
pub fn pick_ok(options: usize, previous: usize, pick: usize) -> bool {
    previous < pick && pick <= options
}

/// Whether `picks` chosen options are a whole choice: one for a single
/// choice, at least one for several.
pub fn count_ok(many: bool, picks: usize) -> bool {
    if many { picks >= 1 } else { picks == 1 }
}

/// Whether a typed answer of `len` bytes may be recorded: only where typing
/// was offered, and never empty.
pub fn typed_ok(offered: bool, len: usize) -> bool {
    offered && len >= 1
}

/// Whether an answer naming `id` takes the queued request `entry`. `fits`
/// says whether the answer is one for the call that request was shown for:
/// the digest of a permission's call, or a choice its question offered.
pub fn takes(entry: u64, id: u64, fits: bool) -> bool {
    fits && entry == id
}

/// Where a request raised onto a queue of `len` requests goes: at the back.
pub fn raise_at(len: usize) -> usize {
    len
}

/// Whether a request of agent `owner` stays when agent `agent` ends.
pub fn keeps(owner: u64, agent: u64) -> bool {
    owner != agent
}

#[cfg(test)]
mod tests {
    use super::{count_ok, keeps, pick_ok, raise_at, shape, takes, typed_ok};

    #[test]
    fn only_the_named_request_that_fits_is_taken() {
        assert!(takes(3, 3, true));
        assert!(!takes(3, 4, true));
        assert!(!takes(3, 3, false));
    }

    #[test]
    fn a_request_goes_to_the_back() {
        for len in [0, 1, 7] {
            assert_eq!(raise_at(len), len);
        }
    }

    #[test]
    fn an_agents_end_withdraws_only_its_requests() {
        assert!(!keeps(1, 1));
        assert!(keeps(2, 1));
    }

    #[test]
    fn a_question_has_two_to_four_options_within_bounds() {
        let ok = |options, distinct| shape(options, distinct, 1, 60, 160, 300);
        assert!(ok(2, true) && ok(4, true));
        assert!(!ok(1, true) && !ok(5, true) && !ok(3, false));
        assert!(!shape(3, true, 0, 10, 10, 10));
        assert!(!shape(3, true, 1, 61, 10, 10));
        assert!(!shape(3, true, 1, 10, 161, 10));
        assert!(!shape(3, true, 1, 10, 10, 0));
        assert!(!shape(3, true, 1, 10, 10, 301));
    }

    #[test]
    fn picks_are_in_range_and_increasing() {
        assert!(pick_ok(3, 0, 1) && pick_ok(3, 1, 3));
        assert!(!pick_ok(3, 0, 0) && !pick_ok(3, 0, 4) && !pick_ok(3, 2, 2));
        assert!(count_ok(false, 1) && !count_ok(false, 2) && !count_ok(false, 0));
        assert!(count_ok(true, 3) && !count_ok(true, 0));
        assert!(typed_ok(true, 4) && !typed_ok(false, 4) && !typed_ok(true, 0));
    }
}
