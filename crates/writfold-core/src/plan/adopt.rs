//! Premise adoption (#327, `docs/rfcs/2026-12-02-premise-pins.md`,
//! "Adoption: implementation amendment"): `plan repin --step --premise
//! --at` records, for one premise of one done step, that a person adopts
//! the record's present revision, with a reason. The done event that
//! recorded the original revision is never rewritten; the adoption is a
//! new file beside it. It is a statement on the record, not a new check:
//! no gate is rerun and no receipt is written.
//!
//! The caller resolves the premise's ID now, hashes its file, lists the
//! run's adoptions oldest first and compares the revision the request
//! names with the present one (text); the decisions are here: which
//! adoption applies to a premise ([`names`], [`in_force`]), how a recorded
//! premise reads under it ([`read`]) and whether an adoption may be
//! written ([`check`]).
//!
//! In the Charon `start_from` list (the whole `plan` module);
//! `proofs/Writfold/Adopt.lean` proves each function for every input.

use super::Node;
use crate::bytes::same;
use crate::pin::{Pin, revision};
use alloc::vec::Vec;

/// What one adoption names: the step (its path) and the premise (its
/// record ID), as bytes.
pub struct Named {
    pub step: Vec<u8>,
    pub record: Vec<u8>,
}

/// A recorded premise of a done step as a reader sees it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reading {
    /// The pin of the revision the done event recorded, against the
    /// present: the completion's own reading, whatever was adopted since.
    pub original: Pin,
    /// The pin the step is read by: against the adopted revision when an
    /// adoption is in force, else the original.
    pub now: Pin,
    /// Whether an adoption is in force: the reading stands on a statement
    /// on the record, not on the completion.
    pub adopted: bool,
}

/// Why an adoption is refused, in the fixed order it is checked.
pub enum Refusal {
    /// The run is closed: it takes no plan write.
    Closed,
    /// The step is not done: there is no completion to adopt for.
    NotDone,
    /// The step is an earlier round of a loop: history, never adopted.
    Superseded,
    /// The step's done event recorded no premise with this ID.
    Undeclared,
    /// The record does not resolve here (missing, ambiguous, unreadable).
    Unresolved,
    /// The revision the request names is not the record's present one.
    NotNamed,
    /// The present revision is the one in force: nothing to adopt.
    Same,
}

/// Whether an adoption applies to the premise `record` of the step
/// `step`: it names both, byte for byte. An adoption of the same record
/// on another step, or of another record on this step, never applies.
pub fn names(adoption: &Named, step: &[u8], record: &[u8]) -> bool {
    same(&adoption.step, step) && same(&adoption.record, record)
}

/// The adoption in force for the premise `record` of the step `step`:
/// the newest (the last; the caller lists them oldest first) that
/// [`names`] it. `None` when none does: the done event's revision is in
/// force.
pub fn in_force(step: &[u8], record: &[u8], adoptions: &[Named]) -> Option<usize> {
    let mut index = adoptions.len();
    while index > 0 {
        index -= 1;
        if names(&adoptions[index], step, record) {
            return Some(index);
        }
    }
    None
}

/// How a recorded premise reads: `recorded` is the revision the done
/// event recorded, `adopted` the revision of the adoption in force (if
/// any), `present` the revision of the one record that answers the ID now
/// (`None` when it does not resolve). The original is always judged
/// against the recorded revision; the step reads by the adopted one when
/// there is one, and says so.
pub fn read(recorded: &[u8], adopted: Option<&[u8]>, present: Option<&[u8]>) -> Reading {
    let original = revision(recorded, present);
    match adopted {
        None => Reading {
            original,
            now: original,
            adopted: false,
        },
        Some(revised) => Reading {
            original,
            now: revision(revised, present),
            adopted: true,
        },
    }
}

/// Whether an adoption may be written: the run is open (`writable`), the
/// step is done and of the newest round (`superseded` false), its done
/// event recorded the premise the request selects (`declared`), the record
/// resolves now (`present`), the request names that present revision
/// (`named`), and it differs from the revision in force (`in_force`).
pub fn check(
    writable: bool,
    node: &Node,
    superseded: bool,
    declared: bool,
    in_force: &[u8],
    present: Option<&[u8]>,
    named: bool,
) -> Result<(), Refusal> {
    if !writable {
        return Err(Refusal::Closed);
    }
    if !node.done {
        return Err(Refusal::NotDone);
    }
    if superseded {
        return Err(Refusal::Superseded);
    }
    if !declared {
        return Err(Refusal::Undeclared);
    }
    match present {
        None => Err(Refusal::Unresolved),
        Some(now) => {
            if !named {
                return Err(Refusal::NotNamed);
            }
            if same(in_force, now) {
                return Err(Refusal::Same);
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Named, Reading, Refusal, check, in_force, names, read};
    use crate::pin::Pin;
    use crate::plan::Node;
    use alloc::vec;

    fn named(step: &str, record: &str) -> Named {
        Named {
            step: step.as_bytes().to_vec(),
            record: record.as_bytes().to_vec(),
        }
    }

    #[test]
    fn an_adoption_applies_to_its_own_step_and_record_only() {
        let a = named("c#1/retire", "HBR-7");
        assert!(names(&a, b"c#1/retire", b"HBR-7"));
        assert!(!names(&a, b"c#1/review", b"HBR-7"));
        assert!(!names(&a, b"c#1/retire", b"HBR-8"));
        let list = vec![
            named("c#1/retire", "HBR-7"),
            named("c#1/review", "HBR-7"),
            named("c#1/retire", "HBR-7"),
            named("c#1/retire", "C-1"),
        ];
        assert_eq!(in_force(b"c#1/retire", b"HBR-7", &list), Some(2));
        assert_eq!(in_force(b"c#1/review", b"HBR-7", &list), Some(1));
        assert_eq!(in_force(b"c#1/retire", b"C-1", &list), Some(3));
        assert_eq!(in_force(b"c#1/other", b"HBR-7", &list), None);
        assert_eq!(in_force(b"c#1/retire", b"HBR-7", &[]), None);
    }

    #[test]
    fn the_original_reading_never_changes_and_an_adoption_says_so() {
        let presents = [None, Some(&b"a"[..]), Some(&b"b"[..])];
        for present in presents {
            let plain = read(b"a", None, present);
            let original = crate::pin::revision(b"a", present);
            assert_eq!(
                plain,
                Reading {
                    original,
                    now: original,
                    adopted: false
                }
            );
            let adopted = read(b"a", Some(b"b"), present);
            assert_eq!(adopted.original, original);
            assert!(adopted.adopted);
            assert_eq!(adopted.now == Pin::Held, present == Some(&b"b"[..]));
        }
    }

    #[test]
    fn an_adoption_needs_a_done_step_a_resolved_named_and_moved_premise() {
        let done = Node {
            done: true,
            skipped: false,
        };
        assert!(check(true, &done, false, true, b"a", Some(b"b"), true).is_ok());
        let refused = |r: Result<(), Refusal>| r.err();
        assert!(matches!(
            refused(check(false, &done, false, true, b"a", Some(b"b"), true)),
            Some(Refusal::Closed)
        ));
        let open = Node {
            done: false,
            skipped: false,
        };
        assert!(matches!(
            refused(check(true, &open, false, true, b"a", Some(b"b"), true)),
            Some(Refusal::NotDone)
        ));
        assert!(matches!(
            refused(check(true, &done, true, true, b"a", Some(b"b"), true)),
            Some(Refusal::Superseded)
        ));
        assert!(matches!(
            refused(check(true, &done, false, false, b"a", Some(b"b"), true)),
            Some(Refusal::Undeclared)
        ));
        assert!(matches!(
            refused(check(true, &done, false, true, b"a", None, true)),
            Some(Refusal::Unresolved)
        ));
        assert!(matches!(
            refused(check(true, &done, false, true, b"a", Some(b"b"), false)),
            Some(Refusal::NotNamed)
        ));
        assert!(matches!(
            refused(check(true, &done, false, true, b"a", Some(b"a"), true)),
            Some(Refusal::Same)
        ));
    }
}
