use super::Delta::{Changed, Same, Unknown};
use super::{Comparison, Observation, compare, delta, outcome_delta};
use crate::gate::Outcome;

fn prior() -> Observation {
    Observation {
        round: 2,
        context: b"run/loop/body/gate/repo/scope".to_vec(),
        receipt: b"a.json".to_vec(),
        subject: b"scope-digest".to_vec(),
        inputs: b"[]".to_vec(),
        definition: b"checker".to_vec(),
        outcome: Outcome::Fail,
    }
}

fn rerun() -> Observation {
    Observation {
        round: 3,
        receipt: b"b.json".to_vec(),
        ..prior()
    }
}

const REPEATED: Comparison = Comparison {
    reused: false,
    subject: Same,
    inputs: Same,
    definition: Same,
    outcome: Same,
};

#[test]
fn compare_separates_reuse_from_a_rerun_and_a_flaky_result() {
    let p = prior();
    let reused = Observation {
        round: 3,
        ..prior()
    };
    let flaky = Observation {
        outcome: Outcome::Pass,
        ..rerun()
    };
    assert_eq!(
        compare(Some(&p), Some(&reused)),
        Some(Comparison {
            reused: true,
            ..REPEATED
        })
    );
    assert_eq!(compare(Some(&p), Some(&rerun())), Some(REPEATED));
    assert_eq!(
        compare(Some(&p), Some(&flaky)),
        Some(Comparison {
            outcome: Changed,
            ..REPEATED
        })
    );
}

#[test]
fn compare_keeps_each_dimension_and_withholds_incompatible_outcomes() {
    let p = prior();
    let mut c = rerun();
    c.subject.push(1);
    let mut expected = Comparison {
        subject: Changed,
        ..REPEATED
    };
    assert_eq!(compare(Some(&p), Some(&c)), Some(expected));
    c.inputs = b"[(decision,revision)]".to_vec();
    expected.inputs = Changed;
    assert_eq!(compare(Some(&p), Some(&c)), Some(expected));
    c.subject.clear();
    expected.subject = Unknown;
    c.definition.push(1);
    expected.definition = Changed;
    expected.outcome = Unknown;
    assert_eq!(compare(Some(&p), Some(&c)), Some(expected));
    c.definition.clear();
    expected.definition = Unknown;
    assert_eq!(compare(Some(&p), Some(&c)), Some(expected));
}

#[test]
fn compare_requires_both_observations_references_and_one_context() {
    let p = prior();
    let mut c = rerun();
    assert_eq!(compare(None, Some(&c)), None);
    assert_eq!(compare(Some(&p), None), None);
    c.context.push(0);
    assert_eq!(compare(Some(&p), Some(&c)), None);
    c.context.clear();
    assert_eq!(compare(Some(&p), Some(&c)), None);
    let mut c = rerun();
    c.receipt.clear();
    assert_eq!(compare(Some(&p), Some(&c)), None);
    let mut p = p;
    p.receipt.clear();
    assert_eq!(compare(Some(&p), Some(&rerun())), None);
    assert_eq!(compare(Some(&p), Some(&c)), None);
}

#[test]
fn compare_only_adjacent_recorded_body_rounds_without_wraparound() {
    for (a, b) in [(0, 1), (1, 2), (2, 2), (2, 4), (3, 2), (u64::MAX, 0)] {
        let p = Observation {
            round: a,
            ..prior()
        };
        let c = Observation {
            round: b,
            ..rerun()
        };
        assert_eq!(compare(Some(&p), Some(&c)), None);
    }
    let p = Observation {
        round: u64::MAX - 1,
        ..prior()
    };
    let c = Observation {
        round: u64::MAX,
        ..rerun()
    };
    assert_eq!(compare(Some(&p), Some(&c)), Some(REPEATED));
}

#[test]
fn delta_never_equates_absence_or_unknown_results() {
    assert_eq!(delta(b"", b""), Unknown);
    assert_eq!(delta(b"", b"a"), Unknown);
    assert_eq!(delta(b"a", b""), Unknown);
    assert_eq!(delta(b"ab", b"ac"), Changed);
    for a in [Outcome::Unknown, Outcome::Pass, Outcome::Fail] {
        assert_eq!(outcome_delta(Same, a, Outcome::Unknown), Unknown);
        assert_eq!(outcome_delta(Same, Outcome::Unknown, a), Unknown);
        assert_eq!(outcome_delta(Changed, a, Outcome::Pass), Unknown);
        assert_eq!(outcome_delta(Unknown, Outcome::Fail, a), Unknown);
    }
}
