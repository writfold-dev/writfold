//! Where a conversation may be cut (#457, `proofs/Calculus/Compact.lean`).
//! A cut keeps the newest `keep` items and falls only where no call lacks
//! its result, so a response's calls stay with their results, however many
//! it made (#1597). It is refused when the items are not grouped, while a
//! call is open, and when the rows the harness must put back after it would
//! not fit the budget, so no obligation is silently dropped for room.
//! [`before`] says whether a cut is tried before a request of a turn.
//!
//! Laws (each a theorem in `Calculus.Compact`, linked by `*_implements`):
//! - `cut_bounded`, `cut_keeps`, `cut_keeps_unsent`: the cut lies within
//!   the conversation and keeps at least the newest `keep` items, so asked
//!   to keep what no request has carried yet, it drops none of it.
//! - `cut_whole`, `cut_latest`: the cut is where no call lacks its result,
//!   and at the latest such place that keeps the newest `keep`.
//! - `cut_parts_none`, `cut_pairs`: of grouped items, what is kept is
//!   grouped, and so does not start with a result.
//! - `plan_parted`, `plan_open`, `plan_tiny`: items that are not grouped,
//!   items with a call open and rows that do not fit are never cut for.
//! - `plan_cut_fits`, `plan_parts_none`: a planned cut is at `cut_at`, and
//!   whatever the host hands over, it parts no result from its call.
//! - `due_iff`, `never_due_unlimited`: a compaction is due exactly when the
//!   context has reached a non-zero limit; a zero limit is never due.
//! - of `before`: `cut_needs_due`, `appended_counts`, `cut_spaced`,
//!   `hard_always_tries`, `summaries_spaced`, `over_limit_only_spaced`,
//!   `spent_never_cuts`, `summary_leaves_one`, `last_request_cuts_bare`,
//!   `never_cut_unlimited`.

/// One item of a conversation, by what it is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Item {
    /// What the operator asked.
    Prompt,
    /// What the model said.
    Said,
    /// A call the model made.
    Call,
    /// The result or refusal of a call, after it.
    Output,
}

/// What may be done to a conversation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Plan {
    /// Drop the first `n` items and keep the rest.
    Cut(usize),
    /// A call is open: its result is still to come.
    Open,
    /// What must be put back does not fit the budget: stop.
    Tiny,
    /// The items are not grouped: a result has no call before it.
    Parted,
}

/// What comes before a turn's next request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Before {
    /// The request.
    Go,
    /// A cut first; `summary`: the model is asked for one.
    Cut { summary: bool },
}

/// How many calls lack a result after `item`, with `open` lacking one
/// before it. No conversation has more calls than `usize` counts.
fn after(open: usize, item: Item) -> usize {
    match item {
        Item::Call => {
            if open < usize::MAX {
                open + 1
            } else {
                open
            }
        }
        Item::Output => {
            if open > 0 {
                open - 1
            } else {
                0
            }
        }
        Item::Prompt | Item::Said => open,
    }
}

/// Whether `item` is a result with no call lacking one before it.
fn orphan(open: usize, item: Item) -> bool {
    match item {
        Item::Output => open == 0,
        Item::Prompt | Item::Said | Item::Call => false,
    }
}

/// How many calls lack a result after all of `items`; none when a result
/// came with no call lacking one.
fn open_calls(items: &[Item]) -> Option<usize> {
    let mut at = 0;
    let mut open = 0;
    while at < items.len() {
        let item = items[at];
        if orphan(open, item) {
            return None;
        }
        open = after(open, item);
        at += 1;
    }
    Some(open)
}

/// The index of the first kept item: the latest place, at or before the one
/// where the newest `keep` items begin, where no call lacks its result.
#[expect(
    clippy::implicit_saturating_sub,
    reason = "the extraction proves this subtraction guarded by the comparison"
)]
pub fn cut_at(items: &[Item], keep: usize) -> usize {
    let len = items.len();
    let want = if keep < len { len - keep } else { 0 };
    let mut at = 0;
    let mut open = 0;
    let mut last = 0;
    while at < want {
        open = after(open, items[at]);
        at += 1;
        if open == 0 {
            last = at;
        }
    }
    last
}

/// The plan for cutting: refused for items that are not grouped and while a
/// call is open, both read from the items; refused when the rows owed after
/// the cut (`owed`, in the host's unit) exceed the budget; else the cut.
pub fn plan(items: &[Item], keep: usize, owed: usize, budget: usize) -> Plan {
    let open = match open_calls(items) {
        Some(open) => open,
        None => return Plan::Parted,
    };
    if open > 0 {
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

/// Whether `reported` and `added` together have reached the mark; zero is
/// no mark. Written so that the sum cannot overflow.
fn reached(reported: u64, added: u64, mark: u64) -> bool {
    mark > 0 && (added >= mark || reported >= mark - added)
}

/// What comes before a request of a turn whose calls all have results. The
/// size is the provider's last number, `reported`, and an estimate of what
/// was appended since, `added`. From `limit` a cut is tried when `gap` of
/// the session's requests were sent since one was; from `hard` no gap holds
/// a try back, and only its summary is spaced. `left` is how many requests
/// the turn may still make: with none it is not cut, and a summary never
/// takes the last.
pub fn before(
    reported: u64,
    added: u64,
    limit: u64,
    hard: u64,
    since: usize,
    gap: usize,
    left: usize,
) -> Before {
    if left == 0 {
        return Before::Go;
    }
    let spaced = gap <= since;
    let room = 2 <= left;
    if reached(reported, added, hard) {
        return Before::Cut {
            summary: spaced && room,
        };
    }
    if reached(reported, added, limit) && spaced {
        return Before::Cut { summary: room };
    }
    Before::Go
}

#[cfg(test)]
mod tests;
