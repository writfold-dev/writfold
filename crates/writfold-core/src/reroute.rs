//! Admission and replay of an immutable plan revision (#110). The caller
//! supplies complete fold facts, the result of the route permutation check
//! and the two exact parent tokens. A revision is never a gate verdict.
use crate::pin::{Pin, revision};

/// At the cut being decided, not at the end of the run's history.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Basis {
    pub open: bool,
    pub clean: bool,
    pub flat: bool,
    pub pinned: bool,
    pub policy_same: bool,
    pub permutation: bool,
    pub changed: bool,
}

/// Check the named parent again under the write lock. On replay the cut
/// supplies the parent, not the current checkout or latest policy.
pub fn admit(b: &Basis, expected: &[u8], parent: Option<&[u8]>) -> bool {
    if !matches!(revision(expected, parent), Pin::Held) {
        return false;
    }
    b.open && b.clean && b.flat && b.pinned && b.policy_same && b.permutation && b.changed
}

/// `Some(true)` consumes the unique next revision. `Some(false)` finishes
/// only when every revision and every event has been accounted for. `None`
/// leaves no route: never break ties by time, file order or a readable child.
pub fn next(remaining: usize, children: usize, all_current: bool) -> Option<bool> {
    if remaining == 0 {
        if children == 0 && all_current {
            return Some(false);
        }
    } else if children == 1 {
        return Some(true);
    }
    None
}

/// A closed window cannot rewind the next one. Equal checkpoint counts
/// are legal. Only delivery bindings (not e.g. gate receipts) are exclusive.
pub fn segment(previous: u64, begin: u64, end: u64, fresh: bool) -> bool {
    previous <= begin && begin <= end && fresh
}

/// Given a predecessor, use its boundary except on entry to a new child
/// splice. A parent after its children is a return, not a new entry.
pub fn inherit(first: bool, root: bool, returning: bool) -> bool {
    !first || root || returning
}

/// A reachable interrupted splice can be retried but not closed over.
pub fn settled(pending: bool, reachable: bool, closing: bool) -> bool {
    !pending || (reachable && !closing)
}

/// Whether `id` appears in `set` (#1775).
pub fn in_set(id: u32, set: &[u32]) -> bool {
    let mut i = 0;
    while i < set.len() {
        if set[i] == id {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether `record` belongs to a step's `saw`-based window (#1775):
/// for a closed step, what its closing records saw (`step_saw`) and the
/// previous step's closing records (`prev_saw`) did not; for an open step,
/// everything the previous step's closing records did not see.
pub fn window_member(record: u32, prev_saw: &[u32], step_saw: &[u32], closed: bool) -> bool {
    if closed {
        in_set(record, step_saw) && !in_set(record, prev_saw)
    } else {
        !in_set(record, prev_saw)
    }
}

/// Whether the KB changed since the step before closed (#1775): `true` when
/// there is at least one recorded prior digest and `present` differs from
/// every one of them.
pub fn kb_changed_since(present: u32, prev_digests: &[u32]) -> bool {
    !prev_digests.is_empty() && !in_set(present, prev_digests)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_input_is_required_and_the_parent_is_exact() {
        for flags in 0..128 {
            let basis = Basis {
                open: flags & 1 != 0,
                clean: flags & 2 != 0,
                flat: flags & 4 != 0,
                pinned: flags & 8 != 0,
                policy_same: flags & 16 != 0,
                permutation: flags & 32 != 0,
                changed: flags & 64 != 0,
            };
            assert_eq!(admit(&basis, b"old", Some(b"old")), flags == 127);
            assert!(!admit(&basis, b"old", Some(b"older")));
            assert!(!admit(&basis, b"old", None));
            assert!(!admit(&basis, b"", Some(b"")));
        }
    }

    #[test]
    fn history_never_rewinds_or_spends_a_delivery_twice() {
        assert!(segment(0, 1, 2, true));
        assert!(segment(u64::MAX, u64::MAX, u64::MAX, true));
        assert!(!segment(2, 1, 3, true));
        assert!(!segment(0, 2, 1, true));
        assert!(!segment(0, 1, 2, false));
        for a in [true, false] {
            for b in [true, false] {
                for c in [true, false] {
                    assert_eq!(!inherit(a, b, c), (a, b, c) == (true, false, false));
                    assert_eq!(settled(a, b, c), !a || (b, c) == (true, false));
                }
            }
        }
    }

    #[test]
    fn no_arbitrary_winner_and_no_unconsumed_history() {
        for remaining in [0, 1, 2, usize::MAX] {
            for children in [0, 1, 2, usize::MAX] {
                for complete in [false, true] {
                    let decision = next(remaining, children, complete);
                    assert_eq!(decision == Some(true), remaining > 0 && children == 1);
                    assert_eq!(
                        decision == Some(false),
                        (remaining, children, complete) == (0, 0, true)
                    );
                }
            }
        }
    }
}
