//! Where a conversation may be cut (#457, #1597, `proofs/Calculus/Compact.lean`).
//! The context is cut only at a whole place (every call before it has its
//! result before it), keeping the newest `keep` items and parting no result
//! from its call even when one response makes several calls; a cut is
//! refused when the items are not grouped, when a call is open, or when the
//! rows owed after the cut do not fit the budget.
//!
//! `before` decides whether a cut is tried before a turn's next request,
//! and whether a summary is asked for (#1588).

/// One item of a conversation, by what it is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Item {
    /// What the operator asked.
    Prompt,
    /// What the model said.
    Said,
    /// A call the model made.
    Call,
    /// The result or refusal of a call.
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
    /// The items are not grouped: some result has no call before it.
    Parted,
}

/// What comes before a turn's next request (#1588).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Before {
    /// Send the request without cutting.
    Go,
    /// Cut first; `summary` says whether the model is asked for a summary.
    Cut { summary: bool },
}

/// The index of the first kept item: the latest whole place at or before
/// the wanted index where every call before it has its result before it.
#[expect(
    clippy::implicit_saturating_sub,
    reason = "the extraction proves these subtractions guarded by the comparisons"
)]
pub fn cut_at(items: &[Item], keep: usize) -> usize {
    let len = items.len();
    let want = if keep < len { len - keep } else { 0 };
    let mut i: usize = 0;
    let mut open: usize = 0;
    let mut last: usize = 0;
    while i < want {
        match items[i] {
            Item::Call => {
                open += 1;
            }
            Item::Output => {
                if open > 0 {
                    open -= 1;
                }
            }
            Item::Prompt | Item::Said => {}
        }
        i += 1;
        if open == 0 {
            last = i;
        }
    }
    last
}

/// The plan for cutting: refused when the items are not grouped, refused
/// while a call is open, refused when the rows owed after the cut exceed
/// the budget, else the cut at `cut_at`.
pub fn plan(items: &[Item], keep: usize, owed: usize, budget: usize) -> Plan {
    let len = items.len();
    let mut i: usize = 0;
    let mut open: usize = 0;
    while i < len {
        match items[i] {
            Item::Call => {
                open += 1;
            }
            Item::Output => {
                if open == 0 {
                    return Plan::Parted;
                }
                open -= 1;
            }
            Item::Prompt | Item::Said => {}
        }
        i += 1;
    }
    if open != 0 {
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

/// Whether a cut is tried before a turn's next request, and whether its
/// summary is asked for (#1588).
pub fn before(
    reported: u64,
    added: u64,
    limit: u64,
    hard: u64,
    since: u64,
    gap: u64,
    left: u64,
) -> Before {
    if left == 0 {
        return Before::Go;
    }
    let total = if added > u64::MAX - reported {
        u64::MAX
    } else {
        reported + added
    };
    if due(total, hard) {
        return Before::Cut {
            summary: since >= gap && left >= 2,
        };
    }
    if due(total, limit) && since >= gap {
        return Before::Cut { summary: left >= 2 };
    }
    Before::Go
}

#[cfg(test)]
mod tests;
