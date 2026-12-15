use super::*;

const COMMAND: Command = Command {
    mechanical: true,
    subject: Subject::Repository,
    stores: 0,
    scope: 1,
};
const PRIMARY: Candidate = Candidate {
    named: true,
    primary: true,
    mirror: false,
    key: 0,
};
const FILING: Filing = Filing {
    mechanical: true,
    subject: Subject::Repository,
    scope: 1,
    key: Some(0),
    evidence: Evidence {
        outcome: Outcome::Fail,
        same_definition: true,
        same_scope: true,
        bound: true,
    },
    path: 2,
    pin: 3,
};
const FAILED: Standing = Standing::Checked(State::Failed);
const WITNESS: Witness = Witness {
    key: 0,
    path: 2,
    pin: 3,
};

#[test]
fn repository_key_needs_one_declaration_by_both_name_and_remote() {
    assert_eq!(repository_key(&COMMAND, &[]), None);
    for named in [true, false] {
        for primary in [true, false] {
            for mirror in [true, false] {
                let c = Candidate {
                    named,
                    primary,
                    mirror,
                    key: 17,
                };
                let single = (named && (primary || mirror)).then_some(c.key);
                assert_eq!(repository_key(&COMMAND, &[c]), single);
                let distinct = (!named && !primary && !mirror).then_some(PRIMARY.key);
                assert_eq!(repository_key(&COMMAND, &[PRIMARY, c]), distinct);
                assert_eq!(repository_key(&COMMAND, &[c, PRIMARY]), distinct);
            }
        }
    }
    assert_eq!(repository_key(&COMMAND, &[PRIMARY, PRIMARY]), None);
}

#[test]
fn repository_key_and_capture_exclude_other_commands_and_ambiguous_subjects() {
    for command in [
        Command {
            stores: 1,
            ..COMMAND
        },
        Command {
            mechanical: false,
            ..COMMAND
        },
        Command {
            subject: Subject::Record,
            ..COMMAND
        },
        Command {
            subject: Subject::Delivery,
            ..COMMAND
        },
    ] {
        assert_eq!(repository_key(&command, &[PRIMARY]), None);
        assert_eq!(
            capture_exit(&command, &[PRIMARY], FAILED, Some(&FILING)),
            None
        );
    }
    assert_eq!(
        capture_exit(&COMMAND, &[PRIMARY, PRIMARY], FAILED, Some(&FILING)),
        None
    );
}

#[test]
fn capture_exit_requires_the_checked_state_for_this_outcome() {
    for (outcome, state) in [
        (Outcome::Fail, State::Failed),
        (Outcome::Pass, State::Satisfied),
        (Outcome::Unknown, State::Unknown),
    ] {
        let mut f = FILING;
        f.evidence.outcome = outcome;
        for standing in [
            Standing::Checked(State::Open),
            Standing::Checked(State::Stale),
            Standing::Checked(State::Satisfied),
            FAILED,
            Standing::Checked(State::Unknown),
            Standing::Attested,
            Standing::Waived,
        ] {
            assert_eq!(
                capture_exit(&COMMAND, &[PRIMARY], standing, Some(&f)),
                (standing == Standing::Checked(state)).then_some(WITNESS)
            );
        }
    }
}

#[test]
fn capture_exit_withholds_on_each_missing_binding_or_pin() {
    let capture = |f: Option<&Filing>| capture_exit(&COMMAND, &[PRIMARY], FAILED, f);
    assert_eq!(capture(None), None);
    let e = FILING.evidence;
    for f in [
        Filing {
            key: None,
            ..FILING
        },
        Filing {
            key: Some(9),
            ..FILING
        },
        Filing { scope: 9, ..FILING },
        Filing {
            mechanical: false,
            ..FILING
        },
        Filing {
            subject: Subject::Record,
            ..FILING
        },
        Filing {
            subject: Subject::Delivery,
            ..FILING
        },
        Filing {
            evidence: Evidence { bound: false, ..e },
            ..FILING
        },
        Filing {
            evidence: Evidence {
                same_definition: false,
                ..e
            },
            ..FILING
        },
        Filing {
            evidence: Evidence {
                same_scope: false,
                ..e
            },
            ..FILING
        },
    ] {
        assert_eq!(capture(Some(&f)), None);
    }
}

#[test]
fn capture_exit_uses_the_gate_selection_without_searching_for_a_better_binding() {
    let mut newer = Filing {
        path: 4,
        pin: 5,
        ..FILING
    };
    let capture = |second: Filing| {
        let filings = [FILING, second];
        let (state, at) = crate::gate::state(&filings.map(|f| f.evidence));
        capture_exit(
            &COMMAND,
            &[PRIMARY],
            Standing::Checked(state),
            at.and_then(|i| filings.get(i)),
        )
    };
    assert_eq!(
        capture(newer),
        Some(Witness {
            key: 0,
            path: 4,
            pin: 5
        })
    );
    newer.key = None;
    assert_eq!(capture(newer), None);
    // Only gate::state can select the older filing, here because a pin moved.
    newer.evidence.same_scope = false;
    assert_eq!(capture(newer), Some(WITNESS));
}
