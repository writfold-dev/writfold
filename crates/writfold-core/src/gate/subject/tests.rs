//! The laws of `gate::subject`, over every small input.

use super::{Answer, File, Subject, answer, bound, fresh, same, withdrawn};
use crate::gate::bound_record;
use alloc::vec;
use alloc::vec::Vec;

/// Every list of at most three of these digests.
fn digests() -> Vec<Vec<Vec<u8>>> {
    let mut all: Vec<Vec<Vec<u8>>> = vec![Vec::new()];
    let mut last = all.clone();
    for _ in 0..3 {
        let mut next = Vec::new();
        for list in &last {
            for digest in DIGESTS {
                let mut longer = list.clone();
                longer.push(digest.to_vec());
                next.push(longer);
            }
        }
        all.extend(next.clone());
        last = next;
    }
    all
}

const BOOLS: [bool; 2] = [false, true];
const DIGESTS: [&[u8]; 3] = [b"", b"a", b"ab"];

/// Every list of at most four subjects.
fn lists() -> Vec<Vec<Subject>> {
    let mut all: Vec<Vec<Subject>> = vec![Vec::new()];
    let mut last = all.clone();
    for _ in 0..4 {
        let mut next = Vec::new();
        for list in &last {
            for met in BOOLS {
                for withdrawn in BOOLS {
                    let mut longer = list.clone();
                    longer.push(Subject { met, withdrawn });
                    next.push(longer);
                }
            }
        }
        all.extend(next.clone());
        last = next;
    }
    all
}

#[test]
fn a_subject_is_itself_only_when_read() {
    for recorded in DIGESTS {
        for wanted in DIGESTS {
            let one = !recorded.is_empty() && recorded == wanted;
            assert_eq!(same(recorded, wanted), one);
        }
    }
}

#[test]
fn bound_is_gate_bound_under_the_declaration() {
    for same_run in BOOLS {
        for same_subject in BOOLS {
            for intact in BOOLS {
                for declared in BOOLS {
                    for recorded in DIGESTS {
                        for wanted in DIGESTS {
                            let about = if declared {
                                !recorded.is_empty() && recorded == wanted
                            } else {
                                recorded.is_empty()
                            };
                            let is =
                                bound(same_run, same_subject, declared, recorded, wanted, intact);
                            assert_eq!(is, same_run && same_subject && about && intact);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_record_gate_needs_its_record_and_its_subject() {
    for (record, about) in [(b"d".as_slice(), b"a"), (b"e", b"a"), (b"d", b"b")] {
        let same_record = bound_record(true, b"D-1", record, b"D-1", b"d", true);
        let both = bound(true, same_record, true, about, b"a", true);
        assert_eq!(both, record == b"d" && about == b"a");
    }
}

fn file(name: &[u8], digest: &[u8]) -> File {
    File {
        name: name.to_vec(),
        digest: digest.to_vec(),
    }
}

#[test]
fn a_given_file_must_be_the_one_recorded() {
    let recorded = [file(b"brief", b"1"), file(b"body", b"2")];
    assert!(fresh(&recorded, &[]));
    assert!(fresh(&[], &[]));
    assert!(fresh(
        &recorded,
        &[file(b"body", b"2"), file(b"brief", b"1")]
    ));
    assert!(!fresh(&recorded, &[file(b"brief", b"2")]));
    assert!(!fresh(
        &recorded,
        &[file(b"brief", b"1"), file(b"body", b"1")]
    ));
    assert!(!fresh(&recorded, &[file(b"claims", b"1")]));
    assert!(!fresh(&[], &[file(b"brief", b"1")]));
    assert!(!fresh(&[file(b"brief", b"")], &[file(b"brief", b"")]));
    let twice = [file(b"brief", b"1"), file(b"brief", b"2")];
    assert!(!fresh(&twice, &[file(b"brief", b"1")]));
    assert!(!fresh(&twice, &[file(b"brief", b"2")]));
}

#[test]
fn a_withdrawal_covers_only_what_it_saw() {
    for seen in digests() {
        for receipts in digests() {
            let every = receipts.iter().all(|r| !r.is_empty() && seen.contains(r));
            let is = withdrawn(true, true, b"a", b"a", true, &seen, &receipts);
            assert_eq!(is, every, "{seen:?} {receipts:?}");
        }
    }
}

#[test]
fn a_receipt_it_did_not_see_spends_it_whatever_the_count() {
    let saw = [b"one".to_vec(), b"two".to_vec()];
    assert!(withdrawn(true, true, b"a", b"a", true, &saw, &saw));
    assert!(withdrawn(true, true, b"a", b"a", true, &saw, &saw[..1]));
    assert!(withdrawn(true, true, b"a", b"a", true, &[], &[]));
    let other = [b"three".to_vec()];
    assert!(!withdrawn(true, true, b"a", b"a", true, &saw, &other));
    assert!(!withdrawn(true, true, b"a", b"a", true, &[], &other));
}

#[test]
fn a_withdrawal_that_is_not_bound_covers_nothing() {
    for same_run in BOOLS {
        for same_subject in BOOLS {
            for intact in BOOLS {
                for recorded in DIGESTS {
                    for wanted in DIGESTS {
                        let is =
                            withdrawn(same_run, same_subject, recorded, wanted, intact, &[], &[]);
                        let subject = !recorded.is_empty() && recorded == wanted;
                        assert_eq!(is, same_run && same_subject && intact && subject);
                    }
                }
            }
        }
    }
}

#[test]
fn a_reader_that_names_none_needs_every_subject() {
    for list in lists() {
        let asked: Vec<usize> = (0..list.len()).filter(|i| !list[*i].withdrawn).collect();
        let owed = asked.iter().rev().find(|i| !list[**i].met);
        let expected = match owed {
            Some(index) => Answer::Unmet(*index),
            None if list.is_empty() => Answer::NoneYet,
            None if asked.is_empty() => Answer::AllWithdrawn,
            None => Answer::Met,
        };
        assert_eq!(answer(None, &list), expected, "{list:?}");
    }
}

#[test]
fn a_reader_that_names_one_judges_that_one() {
    for list in lists() {
        for index in 0..=list.len() {
            let expected = match list.get(index) {
                None => Answer::NoneYet,
                Some(subject) if subject.met => Answer::Met,
                Some(_) => Answer::Unmet(index),
            };
            assert_eq!(answer(Some(index), &list), expected, "{list:?}");
        }
    }
}

#[test]
fn a_withdrawal_meets_nothing_by_itself() {
    for list in lists() {
        for index in 0..list.len() {
            let mut after = list.clone();
            after[index].withdrawn = true;
            if answer(None, &after) == Answer::Met {
                let another =
                    (0..list.len()).any(|j| j != index && !list[j].withdrawn && list[j].met);
                assert!(another, "{list:?} without {index}");
            }
        }
    }
}
