use super::*;

#[test]
fn unrelated_slots_are_checked_but_do_not_advance_the_rank() {
    assert_eq!(slot(0, 0, false, 2, 3), None);
    assert_eq!(slot(1, 1, true, 1, 3), Some(false));
    assert_eq!(slot(2, 2, true, 2, 3), Some(false));
    assert_eq!(slot(3, 3, false, 2, 3), Some(false));
    assert_eq!(slot(4, 4, true, 3, 3), Some(true));
    assert_eq!(slot(5, 5, false, 3, 3), Some(false));
    assert_eq!(slot(3, 4, false, 3, 3), None);
    assert_eq!(slot(5, 4, true, 3, 3), None);
}

#[test]
fn complete_at_the_bound_but_not_over_it_or_ambiguous() {
    let h = History {
        loops: 1,
        gates: 1,
        bodies: 3,
        maximum: 3,
        again: true,
        ..History::default()
    };
    assert!(history(&h));
    for bad in [
        History { invalid: 1, ..h },
        History { disorder: 1, ..h },
        History {
            conflicting_closes: 1,
            ..h
        },
        History { bad_slots: 1, ..h },
        History { loops: 2, ..h },
        History { gates: 0, ..h },
        History { bodies: 4, ..h },
        History { again: false, ..h },
    ] {
        assert!(!history(&bad));
    }
}

#[test]
fn every_unknown_counts_but_reuse_or_change_alone_does_not() {
    let c = Comparison {
        reused: true,
        subject: Delta::Same,
        inputs: Delta::Changed,
        definition: Delta::Same,
        outcome: Delta::Same,
    };
    assert!(partial(None));
    assert!(!partial(Some(&c)));
    assert!(!partial(Some(&Comparison { reused: false, ..c })));
    for gap in [
        Comparison {
            subject: Delta::Unknown,
            ..c
        },
        Comparison {
            inputs: Delta::Unknown,
            ..c
        },
        Comparison {
            definition: Delta::Unknown,
            ..c
        },
        Comparison {
            outcome: Delta::Unknown,
            ..c
        },
    ] {
        assert!(partial(Some(&gap)));
    }
}
