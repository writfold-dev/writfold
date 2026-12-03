//! Gate premises (#326, `docs/rfcs/2026-12-02-premise-pins.md`, "Gate
//! premises: implementation amendment"): a gate definition may declare the
//! KB records its check is about (`premises = ["D-0042"]`), and a receipt
//! records the revision of each as `gate run` observed it. A premise is one
//! more pin of the receipt: the receipt decides only while it recorded the
//! premise set the definition declares now and every pin holds.
//!
//! The caller resolves each declared ID (one record, or unresolved:
//! missing, ambiguous, unreadable), hashes its file, and looks up what the
//! receipt recorded for it; the decisions are here. With no premises,
//! [`evidence`] is exactly [`super::evidence`] under the receipt's other
//! pins, so a gate that declares none decides as before.
//!
//! In the Charon `start_from` list (the whole module);
//! `proofs/Writfold/GatePremise.lean` proves [`pin`], [`same_set`] and
//! [`evidence`] for every input.

use super::{Evidence, Recorded};
use crate::pin::{Pin, current_under, revision};
use alloc::vec::Vec;

/// The pin of one declared premise of a receipt: `recorded` is the
/// revision the receipt recorded for the premise's ID (empty when it
/// recorded none), `present` the revision of the one record that answers
/// the ID now, read only when `resolved`. A premise that does not resolve
/// here (no record, two records, a file that cannot be read) is
/// [`Pin::Unreadable`]: never held, never moved ([`revision`]).
pub fn pin(recorded: &[u8], resolved: bool, present: &[u8]) -> Pin {
    if resolved {
        revision(recorded, Some(present))
    } else {
        revision(recorded, None)
    }
}

/// Whether a receipt recorded exactly the premise IDs the definition
/// declares now, in the same (canonical) order: as many, and each the same
/// bytes. Adding or removing a declared premise is never the same set.
pub fn same_set(declared: &[Vec<u8>], recorded: &[Vec<u8>]) -> bool {
    declared.len() == recorded.len() && crate::command::named(declared, recorded)
}

/// A receipt compared with the present under its pins: [`super::evidence`],
/// about the current definition only when it recorded the declared premise
/// set (`same_set`, [`same_set`]), and about the present only while every
/// pin holds ([`current_under`]): its time pin, if it ages, and one pin per
/// declared premise ([`pin`]). Its outcome and whether it is bound are the
/// receipt's: a premise never stands in for the subject, the run or the
/// check's own answer.
pub fn evidence(
    receipt: &Recorded,
    definition: &[u8],
    content: &[u8],
    same_set: bool,
    pins: &[Pin],
) -> Evidence {
    let e = super::evidence(receipt, definition, content);
    Evidence {
        outcome: e.outcome,
        same_definition: e.same_definition && same_set,
        same_scope: current_under(e.same_scope, pins),
        bound: e.bound,
    }
}

#[cfg(test)]
mod tests {
    use super::{evidence, pin, same_set};
    use crate::gate::{Outcome, Recorded, current};
    use crate::pin::Pin;
    use alloc::vec;
    use alloc::vec::Vec;

    fn receipt(bound: bool) -> Recorded {
        Recorded {
            outcome: Outcome::Pass,
            definition: b"d".to_vec(),
            content: b"c".to_vec(),
            bound,
        }
    }

    #[test]
    fn an_unresolved_premise_never_holds() {
        assert_eq!(pin(b"ab", true, b"ab"), Pin::Held);
        assert_eq!(pin(b"ab", true, b"ac"), Pin::Moved);
        assert_eq!(pin(b"ab", false, b"ab"), Pin::Unreadable);
        assert_eq!(pin(b"", true, b""), Pin::Unreadable);
    }

    #[test]
    fn the_set_is_the_declared_one_exactly() {
        let a: Vec<Vec<u8>> = vec![b"A".to_vec(), b"B".to_vec()];
        assert!(same_set(&a, &a));
        assert!(same_set(&[], &[]));
        assert!(!same_set(&a, &a[..1]));
        assert!(!same_set(&a[..1], &a));
        assert!(!same_set(&a, &[b"A".to_vec(), b"C".to_vec()]));
    }

    #[test]
    fn premises_only_withhold() {
        let pins = [Pin::Held, Pin::Moved, Pin::Aged, Pin::Unreadable];
        for bound in [false, true] {
            let r = receipt(bound);
            let plain = crate::gate::evidence(&r, b"d", b"c");
            assert_eq!(evidence(&r, b"d", b"c", true, &[]), plain);
            for set in [false, true] {
                for p in pins {
                    let e = evidence(&r, b"d", b"c", set, &[p]);
                    assert_eq!(e.outcome, Outcome::Pass);
                    assert_eq!(e.bound, bound);
                    assert_eq!(current(&e), bound && set && p == Pin::Held);
                }
            }
            let other = evidence(&r, b"d", b"x", true, &[Pin::Held]);
            assert!(!current(&other));
        }
    }
}
