//! Fold a run's state over write-once state-change records (#1776).
//!
//! Pure, IO-free kernels extracted with Charon/Aeneas and proved against
//! `proofs/Calculus/Union.lean` in `proofs/Writfold/Conform/Union.lean`.

use alloc::vec::Vec;

/// One write-once state-change record (`runs/<run>/state/<UTC>-<6hex>.json`).
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct StateChange {
    pub id: u32,
    /// `true` for a close (`to = "closed"`), `false` for an open (`to = "open"`).
    pub closes: bool,
    /// `true` when closed as `incomplete`, `false` when `complete`.
    pub incomplete: bool,
    /// IDs of earlier state changes and run records seen by this writer.
    pub saw: Vec<u32>,
}

/// Effective folded state of a run (`Calculus.Union.Reads`).
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum FoldState {
    Open,
    Closed,
    ClosedUnseen(usize),
}

/// Whether `id` appears in `saw`.
pub fn seen_in(id: u32, saw: &[u32]) -> bool {
    let mut i = 0;
    while i < saw.len() {
        if saw[i] == id {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether `changes[idx]` is a deciding head (`Calculus.Union.CHead`): no change
/// in `changes` lists `changes[idx].id` in its `saw` set.
pub fn is_change_head(changes: &[StateChange], idx: usize) -> bool {
    if idx >= changes.len() {
        return false;
    }
    let id = changes[idx].id;
    let mut j = 0;
    while j < changes.len() {
        if seen_in(id, &changes[j].saw) {
            return false;
        }
        j += 1;
    }
    true
}

/// Whether at least one deciding head exists.
pub fn any_head(changes: &[StateChange]) -> bool {
    let mut i = 0;
    while i < changes.len() {
        if is_change_head(changes, i) {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether some deciding head is an opening (`closes == false`).
pub fn any_open_head(changes: &[StateChange]) -> bool {
    let mut i = 0;
    while i < changes.len() {
        if is_change_head(changes, i) && !changes[i].closes {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether some deciding head did not see `record_id` (`unseen_record_not_closed`).
pub fn record_unseen_by_heads(changes: &[StateChange], record_id: u32) -> bool {
    let mut i = 0;
    while i < changes.len() {
        if is_change_head(changes, i) && !seen_in(record_id, &changes[i].saw) {
            return true;
        }
        i += 1;
    }
    false
}

/// Count how many records in `records` were missed by at least one deciding head.
pub fn count_unseen(changes: &[StateChange], records: &[u32]) -> usize {
    let mut count = 0;
    let mut k = 0;
    while k < records.len() {
        if record_unseen_by_heads(changes, records[k]) {
            count += 1;
        }
        k += 1;
    }
    count
}

/// Fold a run's state over its write-once state changes and run records
/// (`Calculus.Union.RunOpen`, `RunClosed`, `closed_not_open`,
/// `unseen_record_not_closed`, `unseen_opening_opens`, #1776).
pub fn state_of(changes: &[StateChange], records: &[u32]) -> FoldState {
    if !any_head(changes) || any_open_head(changes) {
        return FoldState::Open;
    }
    let unseen = count_unseen(changes, records);
    if unseen == 0 {
        FoldState::Closed
    } else {
        FoldState::ClosedUnseen(unseen)
    }
}

/// Whether a run's key is free for a new run (`Calculus.Union.freesKey`,
/// `unseen_keeps_key`, #1776): only a fully closed run frees its key.
pub fn frees_key(state: FoldState) -> bool {
    matches!(state, FoldState::Closed)
}

/// Worst close word across deciding closes (#1776): `true` (`incomplete`) when
/// any deciding close marked the run incomplete.
pub fn close_incomplete(changes: &[StateChange]) -> bool {
    let mut i = 0;
    while i < changes.len() {
        if is_change_head(changes, i) && changes[i].closes && changes[i].incomplete {
            return true;
        }
        i += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn change(id: u32, closes: bool, incomplete: bool, saw: Vec<u32>) -> StateChange {
        StateChange {
            id,
            closes,
            incomplete,
            saw,
        }
    }

    #[test]
    fn fold_state_covers_concurrent_closes_reopens_and_unseen_records() {
        // No changes -> Open
        assert_eq!(state_of(&[], &[10, 11]), FoldState::Open);
        assert!(!frees_key(FoldState::Open));

        // Single close seeing all records -> Closed, frees key
        let c1 = change(1, true, false, vec![10, 11]);
        assert_eq!(
            state_of(core::slice::from_ref(&c1), &[10, 11]),
            FoldState::Closed
        );
        assert!(frees_key(FoldState::Closed));
        assert!(!close_incomplete(core::slice::from_ref(&c1)));

        // Entry 12 arrives unseen by c1 -> ClosedUnseen(1), keeps key
        assert_eq!(
            state_of(core::slice::from_ref(&c1), &[10, 11, 12]),
            FoldState::ClosedUnseen(1)
        );
        assert!(!frees_key(FoldState::ClosedUnseen(1)));

        // Two concurrent closes: c1 saw 10, c2 saw 11 -> both records unseen by one head!
        let c_a = change(1, true, false, vec![10]);
        let c_b = change(2, true, true, vec![11]);
        assert_eq!(
            state_of(&[c_a.clone(), c_b.clone()], &[10, 11]),
            FoldState::ClosedUnseen(2)
        );
        assert!(close_incomplete(&[c_a.clone(), c_b.clone()]));

        // Second close c3 sees both heads and both records -> Closed
        let c3 = change(3, true, false, vec![1, 2, 10, 11]);
        assert_eq!(state_of(&[c_a, c_b, c3], &[10, 11]), FoldState::Closed);

        // Concurrent reopen alongside close -> Open
        let open_head = change(4, false, false, vec![]);
        assert_eq!(state_of(&[c1, open_head], &[10, 11]), FoldState::Open);
    }
}
