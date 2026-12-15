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
