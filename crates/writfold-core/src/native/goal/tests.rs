//! Property tests of `native::goal` against `Calculus.Goal` (#1601).
use super::*;

const WHOS: [Who; 5] = [Who::Operator, Who::Model, Who::Child, Who::Host, Who::File];
const ENDEDS: [Ended; 8] = [
    Ended::Settled,
    Ended::Unsettled,
    Ended::Declined,
    Ended::Withheld,
    Ended::Interrupted,
    Ended::Failed,
    Ended::Spent,
    Ended::None,
];

fn g5() -> Goal {
    Goal {
        check: Some(7),
        granted: 5,
        left: 5,
        stops: 2,
        claims: 2,
        asking: false,
    }
}

#[test]
fn goal_opening_reaching_and_claims_obey_who_rules() {
    let g5 = g5();
    let words = Goal { check: None, ..g5 };
    let met = Evidence {
        fact: Fact::Met,
        fresh: true,
    };
    let stale = Evidence {
        fact: Fact::Met,
        fresh: false,
    };
    let set5 = Event::Set {
        check: Some(7),
        requests: 5,
        stops: 2,
    };
    assert_eq!(step(State::None, Who::Operator, set5), State::Open(g5));
    assert_eq!(
        step(
            State::None,
            Who::Operator,
            Event::Set {
                check: Some(7),
                requests: 0,
                stops: 2,
            },
        ),
        State::None
    );
    for who in [Who::Model, Who::Child, Who::Host, Who::File] {
        assert_eq!(step(State::None, who, set5), State::None);
    }
    assert_eq!(
        step(State::Open(g5), Who::Host, Event::Witness(met)),
        State::Ended(How::Reached)
    );
    assert_eq!(
        step(State::Open(g5), Who::Host, Event::Witness(stale)),
        State::Open(g5)
    );
    assert_eq!(
        step(State::Open(words), Who::Host, Event::Witness(met)),
        State::Open(words)
    );
    assert_eq!(
        step(State::Open(g5), Who::Model, Event::Claim),
        State::Open(Goal {
            asking: true,
            claims: 1,
            ..g5
        })
    );
}

#[test]
fn goal_fuel_stop_wake_and_word_invariants_hold() {
    let g5 = g5();
    let stale = Evidence {
        fact: Fact::Met,
        fresh: false,
    };
    for who in WHOS {
        for last in ENDEDS {
            for running in [false, true] {
                for asking in [false, true] {
                    for wakes in [false, true] {
                        assert_ne!(said(&g5, running, asking, wakes, last), Word::Idle);
                    }
                }
            }
        }
        if matches!(who, Who::Child | Who::File) {
            assert_eq!(step(State::Open(g5), who, Event::Claim), State::Open(g5));
            assert_eq!(step(State::Open(g5), who, Event::More(1)), State::Open(g5));
        }
    }
    assert_eq!(fuel(&State::Open(g5), 20), 5);
    assert_eq!(fuel(&State::None, 20), 20);
    assert_eq!(stops(&State::Open(g5), 8), 2);
    assert_eq!(stops(&State::None, 8), 8);
    assert!(!wake(true, &State::Ended(How::Reached)));
    assert!(!wake(true, &State::Open(Goal { left: 0, ..g5 })));
    assert_eq!(stop(Decision::Deny, false), Decision::Deny);
    assert_eq!(
        stop(Decision::Pass, owes(&State::Open(g5), stale, false)),
        Decision::Deny
    );
}
