//! Where a conversation may be cut (#457, `proofs/Calculus/Compact.lean`).
//! The context is cut only between turns, with the newest `keep` items
//! kept and no result separated from its call; and a cut is refused when
//! the rows the harness must put back after it would not fit the budget,
//! so no obligation is silently dropped for room.
//!
//! Laws (each a theorem in `Calculus.Compact`, linked by `*_implements`):
//! - `cut_bounded`, `cut_keeps`: the cut lies within the conversation and
//!   keeps at least the newest `keep` items.
//! - `cut_pairs`: in a conversation where every result directly follows
//!   its call, the first kept item is never a result.
//! - `plan_open`: with a call still open the plan is never a cut.
//! - `plan_tiny`: rows owed that exceed the budget are never cut for.
//! - `plan_cut_fits`: a cut is planned only when no call is open and what
//!   is owed fits.
//! - `due_iff`, `never_due_unlimited`: a compaction is due exactly when the
//!   context has reached a non-zero limit; a zero limit is never due.

/// One item of a conversation, by what it is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Item {
    /// What the operator asked.
    Prompt,
    /// What the model said.
    Said,
    /// A call the model made.
    Call,
    /// The result or refusal of a call, directly after it.
    Output,
}

/// What may be done to a conversation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Plan {
    /// Drop the first `n` items and keep the rest.
    Cut(usize),
    /// A call is open: not between turns.
    Open,
    /// What must be put back does not fit the budget: stop.
    Tiny,
}

/// Whether an item is a result.
pub fn is_output(item: &Item) -> bool {
    matches!(item, Item::Output)
}

/// The index of the first kept item: the newest `keep` items are kept, and
/// a result that would start the kept part brings its call with it.
#[expect(
    clippy::implicit_saturating_sub,
    reason = "the extraction proves this subtraction guarded by the comparison"
)]
pub fn cut_at(items: &[Item], keep: usize) -> usize {
    let len = items.len();
    let want = if keep < len { len - keep } else { 0 };
    if want > 0 && want < len && is_output(&items[want]) {
        want - 1
    } else {
        want
    }
}

/// The plan for cutting: refused while a call is open, refused when the
/// rows owed after the cut (`owed`, in the host's unit) exceed the
/// budget, else the cut.
pub fn plan(items: &[Item], keep: usize, owed: usize, budget: usize, open: bool) -> Plan {
    if open {
        return Plan::Open;
    }
    if owed > budget {
        return Plan::Tiny;
    }
    Plan::Cut(cut_at(items, keep))
}

/// Whether the context has grown to where a compaction is due: its size
/// has reached `limit`. A zero limit never is, so zero turns it off.
pub fn due(context: u64, limit: u64) -> bool {
    limit > 0 && context >= limit
}

#[cfg(test)]
mod tests;
