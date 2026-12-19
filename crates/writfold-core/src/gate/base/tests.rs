use super::{Base, evidence, moved_during, outcome, pin, receiver_binds};
use crate::gate::{Ending, Kept, Outcome, Recorded, current};
use crate::pin::Pin;

const PINS: [Pin; 4] = [Pin::Held, Pin::Moved, Pin::Aged, Pin::Unreadable];

fn receipt(bound: bool) -> Recorded {
    Recorded {
        outcome: Outcome::Pass,
        definition: b"d".to_vec(),
        content: b"c".to_vec(),
        bound,
    }
}

fn base(declared: bool, recorded: bool, pin: Pin) -> Base {
    Base {
        declared,
        recorded,
        pin,
    }
}

#[test]
fn the_pin_is_held_only_for_one_resolved_commit_that_is_the_recorded_one() {
    assert_eq!(pin(b"91c2", true, b"91c2"), Pin::Held);
    assert_eq!(pin(b"91c2", true, b"5d0e"), Pin::Moved);
    assert_eq!(pin(b"91c2", false, b"91c2"), Pin::Unreadable);
    assert_eq!(pin(b"", true, b""), Pin::Unreadable);
}

#[test]
fn a_base_pin_that_does_not_hold_is_never_current_whatever_the_outcome() {
    for outcome in [Outcome::Pass, Outcome::Fail, Outcome::Unknown] {
        let mut r = receipt(true);
        r.outcome = outcome;
        for p in PINS {
            let e = evidence(&r, b"d", b"c", true, &base(true, true, p), &[]);
            assert_eq!(e.outcome, outcome);
            assert_eq!(current(&e), p == Pin::Held, "{p:?}");
        }
    }
}

#[test]
fn the_definition_decides_whether_a_pin_is_required() {
    let r = receipt(true);
    // A definition that declares a base, a receipt that records none: not
    // current, even when the caller supplies a held pin or none.
    for p in PINS {
        let e = evidence(&r, b"d", b"c", true, &base(true, false, p), &[]);
        assert!(!current(&e), "declared, not recorded, {p:?}");
        let e = evidence(&r, b"d", b"c", true, &base(false, true, p), &[]);
        assert!(!current(&e), "recorded, not declared, {p:?}");
    }
}

#[test]
fn a_base_only_withholds() {
    for bound in [false, true] {
        let r = receipt(bound);
        for (declared, recorded) in [(false, false), (true, true), (true, false), (false, true)] {
            for p in PINS {
                for set in [false, true] {
                    let b = base(declared, recorded, p);
                    let with = evidence(&r, b"d", b"c", set, &b, &[]);
                    let without = crate::gate::premise::evidence(&r, b"d", b"c", set, &[]);
                    assert_eq!(with.outcome, without.outcome);
                    assert_eq!(with.bound, without.bound);
                    assert!(!current(&with) || current(&without));
                }
            }
        }
    }
}

#[test]
fn no_base_is_what_premises_alone_say() {
    for bound in [false, true] {
        let r = receipt(bound);
        for p in PINS {
            for pins in [&[][..], &[Pin::Held][..], &[Pin::Moved][..]] {
                for content in [&b"c"[..], b"x", b""] {
                    // The pin is the caller's to supply or not: it is not read.
                    let b = base(false, false, p);
                    let with = evidence(&r, b"d", content, true, &b, pins);
                    let plain = crate::gate::premise::evidence(&r, b"d", content, true, pins);
                    assert_eq!(with, plain);
                }
            }
        }
    }
}

#[test]
fn a_base_that_moved_while_the_command_ran_is_unknown() {
    assert!(moved_during(b"91c2", b"5d0e"));
    assert!(moved_during(b"91c2", b""));
    assert!(moved_during(b"", b"91c2"));
    assert!(!moved_during(b"91c2", b"91c2"));
    for ending in [Ending::Exited(0), Ending::Exited(1), Ending::TimedOut] {
        for kept in [Kept::Nothing, Kept::All, Kept::Missing] {
            let o = outcome(ending, false, true, kept, true, b"91c2", b"5d0e");
            assert_eq!(o, Outcome::Unknown);
        }
    }
    let same = outcome(
        Ending::Exited(0),
        false,
        true,
        Kept::Nothing,
        true,
        b"a1",
        b"a1",
    );
    assert_eq!(same, Outcome::Pass);
}

#[test]
fn a_receiver_base_binds_only_a_gate_that_declares_one_and_only_the_same_commit() {
    // Nothing declared or nothing named: nothing bound, whatever was recorded.
    for recorded in [&b""[..], b"91c2", b"5d0e"] {
        assert!(receiver_binds(false, true, recorded, b"91c2"));
        assert!(receiver_binds(true, false, recorded, b"91c2"));
        assert!(receiver_binds(false, false, recorded, b""));
    }
    // Declared and named: exactly the receiver's commit.
    assert!(receiver_binds(true, true, b"91c2", b"91c2"));
    assert!(!receiver_binds(true, true, b"5d0e", b"91c2"));
    // A receipt that recorded none, or a receiver base that did not resolve.
    assert!(!receiver_binds(true, true, b"", b"91c2"));
    assert!(!receiver_binds(true, true, b"", b""));
    assert!(!receiver_binds(true, true, b"91c2", b""));
}
