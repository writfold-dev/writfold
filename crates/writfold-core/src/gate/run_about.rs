//! What a gate run is about (#1214, `docs/rfcs/2026-12-24-gate-about.md`):
//! a value the caller names, handed to the command and bound in the receipt.
//!
//! The text values of a receipt are its **subject**; the files are the **state**
//! in which that subject was judged. Within one subject the newest valid
//! receipt decides; a reader that names no subject needs every non-withdrawn
//! subject the run holds receipts about to be met (and at least one to exist).

use alloc::vec::Vec;

/// One named file digest recorded on a receipt or given by a reader.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileDigest {
    /// The declared `about_files` name, numbered one number per name.
    pub name: u32,
    /// The SHA-256 digest bytes of the file's content.
    pub digest: Vec<u8>,
}

/// One subject's standing under the gate's `accept` policy, and whether an
/// active withdrawal covers it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Subject {
    pub met: bool,
    pub withdrawn: bool,
}

/// What a gate that declares `about` answers for a named or unnamed reader.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Answer {
    Met,
    Unmet(usize),
    NoneYet,
    AllWithdrawn,
}

/// Whether two canonical subject digests are both present (non-empty) and
/// equal byte for byte. File digests are not part of them.
pub fn same(recorded: &[u8], wanted: &[u8]) -> bool {
    !recorded.is_empty() && !wanted.is_empty() && crate::bytes::same(recorded, wanted)
}

/// `gate::bound` with the `about` subject condition: a definition that
/// declares `about` binds only what recorded the wanted subject; one that
/// declares none binds only what recorded none.
pub fn bound(
    same_run: bool,
    same_subject: bool,
    declared: bool,
    recorded: &[u8],
    wanted: &[u8],
    intact: bool,
) -> bool {
    if !super::bound(same_run, same_subject, intact) {
        return false;
    }
    if declared {
        same(recorded, wanted)
    } else {
        recorded.is_empty()
    }
}

/// Whether `recorded` contains a file entry matching `name` with the same
/// non-empty `digest`.
pub fn has_file(recorded: &[FileDigest], name: u32, digest: &[u8]) -> bool {
    if digest.is_empty() {
        return false;
    }
    let mut i = 0;
    while i < recorded.len() {
        if recorded[i].name == name && crate::bytes::same(&recorded[i].digest, digest) {
            return true;
        }
        i += 1;
    }
    false
}

/// Every file a reader gave has the digest the receipt recorded for that name.
/// A reader that gives no file takes any recorded state (`fresh(r, &[]) == true`).
pub fn fresh(recorded: &[FileDigest], asked: &[FileDigest]) -> bool {
    let mut i = 0;
    while i < asked.len() {
        if !has_file(recorded, asked[i].name, &asked[i].digest) {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether `digest` appears in `seen`.
pub fn has_digest(seen: &[Vec<u8>], digest: &[u8]) -> bool {
    let mut i = 0;
    while i < seen.len() {
        if crate::bytes::same(&seen[i], digest) {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether a withdrawal statement is in force for a subject: bound to the run
/// and subject as a waiver is, and `seen` names the digest of every valid
/// receipt about the subject now.
pub fn withdrawn(
    same_run: bool,
    same_subject: bool,
    recorded: &[u8],
    wanted: &[u8],
    intact: bool,
    seen: &[Vec<u8>],
    receipts: &[Vec<u8>],
) -> bool {
    if !bound(same_run, same_subject, true, recorded, wanted, intact) {
        return false;
    }
    let mut i = 0;
    while i < receipts.len() {
        if !has_digest(seen, &receipts[i]) {
            return false;
        }
        i += 1;
    }
    true
}

/// Answer for a named or unnamed reader over `subjects` (oldest first).
///
/// With a name `Some(i)`: that subject's own standing (`NoneYet` if out of
/// bounds). With none: `Met` when at least one subject is not withdrawn and
/// every non-withdrawn subject is met; else `Unmet(i)` for the newest
/// non-withdrawn unmet subject; else `NoneYet` (empty) or `AllWithdrawn`.
pub fn answer(named: Option<usize>, subjects: &[Subject]) -> Answer {
    match named {
        Some(i) => {
            if i >= subjects.len() {
                Answer::NoneYet
            } else if subjects[i].met {
                Answer::Met
            } else {
                Answer::Unmet(i)
            }
        }
        None => {
            if subjects.is_empty() {
                return Answer::NoneYet;
            }
            let mut any_active = false;
            let mut i = subjects.len();
            while i > 0 {
                i -= 1;
                let s = subjects[i];
                if !s.withdrawn {
                    if !s.met {
                        return Answer::Unmet(i);
                    }
                    any_active = true;
                }
            }
            if any_active {
                Answer::Met
            } else {
                Answer::AllWithdrawn
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn bound_enforces_declared_about_both_ways() {
        assert!(bound(true, true, true, b"pr=1", b"pr=1", true));
        assert!(!bound(true, true, true, b"pr=1", b"pr=2", true));
        assert!(!bound(true, true, true, b"", b"pr=1", true));
        assert!(!bound(true, true, true, b"pr=1", b"", true));
        assert!(bound(true, true, false, b"", b"", true));
        assert!(!bound(true, true, false, b"pr=1", b"", true));
        assert!(!bound(false, true, true, b"pr=1", b"pr=1", true));
        assert!(!bound(true, false, true, b"pr=1", b"pr=1", true));
        assert!(!bound(true, true, true, b"pr=1", b"pr=1", false));
    }

    #[test]
    fn fresh_checks_only_given_files() {
        let rec = vec![FileDigest {
            name: 1,
            digest: b"aaa".to_vec(),
        }];
        assert!(fresh(&rec, &[]));
        assert!(fresh(&rec, &rec));
        let other = vec![FileDigest {
            name: 1,
            digest: b"bbb".to_vec(),
        }];
        assert!(!fresh(&rec, &other));
    }

    #[test]
    fn withdrawn_is_spent_by_any_unseen_receipt() {
        let r1 = b"r1".to_vec();
        let r1_seen = b"r1".to_vec();
        let r2 = b"r2".to_vec();
        assert!(withdrawn(true, true, b"pr=1", b"pr=1", true, &[], &[],));
        assert!(withdrawn(
            true,
            true,
            b"pr=1",
            b"pr=1",
            true,
            core::slice::from_ref(&r1_seen),
            core::slice::from_ref(&r1),
        ));
        assert!(!withdrawn(
            true,
            true,
            b"pr=1",
            b"pr=1",
            true,
            core::slice::from_ref(&r1_seen),
            &[r1, r2],
        ));
        assert!(!withdrawn(true, true, b"pr=1", b"pr=2", true, &[], &[],));
    }

    #[test]
    fn answer_handles_named_unnamed_and_withdrawn_subjects() {
        assert_eq!(answer(None, &[]), Answer::NoneYet);
        assert_eq!(answer(Some(0), &[]), Answer::NoneYet);
        let all_w = [
            Subject {
                met: false,
                withdrawn: true,
            },
            Subject {
                met: true,
                withdrawn: true,
            },
        ];
        assert_eq!(answer(None, &all_w), Answer::AllWithdrawn);
        assert_eq!(answer(Some(0), &all_w), Answer::Unmet(0));
        assert_eq!(answer(Some(1), &all_w), Answer::Met);

        let mixed = [
            Subject {
                met: false,
                withdrawn: false,
            },
            Subject {
                met: true,
                withdrawn: false,
            },
        ];
        assert_eq!(answer(None, &mixed), Answer::Unmet(0));
        assert_eq!(answer(Some(1), &mixed), Answer::Met);
    }
}
