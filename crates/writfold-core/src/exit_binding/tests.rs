use super::{ExitEvent, ExitReceipt, ExpectedExit, ReferencePin, bind_exit};
use crate::exits::{Delta, Observation, compare};
use crate::gate::{Outcome, Standing, State};
use alloc::vec::Vec;

fn boundary() -> ExpectedExit {
    ExpectedExit {
        run: 1,
        parent: 2,
        round: 3,
        gate: 4,
        closure: 5,
        context: b"run/parent/body/gate/repository/scope".to_vec(),
    }
}

fn pin() -> ReferencePin {
    ReferencePin {
        reference: b"run/gates/failed.json".to_vec(),
        digest: 6,
    }
}

fn event() -> ExitEvent {
    ExitEvent {
        event_count: 1,
        until_count: 1,
        intact: true,
        boundary: boundary(),
        mechanical: true,
        standing: Standing::Checked(State::Failed),
        pin: pin(),
        repository: 7,
        scope: 8,
        definition: b"checker".to_vec(),
    }
}

fn receipt() -> ExitReceipt {
    ExitReceipt {
        candidate_count: 1,
        intact: true,
        retained_intact: true,
        run: 1,
        gate: 4,
        mechanical: true,
        record_subject: false,
        cross_repo_scope: false,
        pin: pin(),
        repository: 7,
        scope: 8,
        definition: b"checker".to_vec(),
        subject: b"snapshot".to_vec(),
        inputs: Some(b"[]".to_vec()),
        outcome: Outcome::Fail,
    }
}

#[cfg(test)]
#[track_caller]
fn rejects(change: impl FnOnce(&mut ExpectedExit, &mut ExitEvent, &mut ExitReceipt)) {
    let (mut w, mut e, mut r) = (boundary(), event(), receipt());
    change(&mut w, &mut e, &mut r);
    assert_eq!(bind_exit(Some(w), e, r, None), None);
}

#[test]
fn bind_exit_requires_the_exact_unique_history_event_and_filing() {
    assert_eq!(bind_exit(None, event(), receipt(), None), None);
    for n in [0, 2] {
        rejects(|_, e, _| e.event_count = n);
        rejects(|_, e, _| e.until_count = n);
        rejects(|_, _, r| r.candidate_count = n);
    }
    rejects(|_, e, _| e.intact = false);
    rejects(|_, _, r| r.intact = false);
    rejects(|_, _, r| r.retained_intact = false);
    rejects(|_, e, _| e.boundary.run += 1);
    rejects(|_, _, r| r.run += 1);
    rejects(|_, e, _| e.boundary.parent += 1);
    rejects(|_, e, _| e.boundary.round += 1);
    rejects(|_, e, _| e.boundary.gate += 1);
    rejects(|_, _, r| r.gate += 1);
    rejects(|_, e, _| e.boundary.closure += 1);
    rejects(|_, e, _| e.boundary.context.push(1));
    rejects(|_, _, r| r.pin.reference.push(1));
    rejects(|_, _, r| r.pin.digest += 1);
    rejects(|_, _, r| r.repository += 1);
    rejects(|_, _, r| r.scope += 1);
    rejects(|_, _, r| r.definition.push(1));
}

#[test]
fn bind_exit_does_not_accept_matching_absences() {
    rejects(|w, e, r| (w.run, e.boundary.run, r.run) = (0, 0, 0));
    rejects(|w, e, _| (w.parent, e.boundary.parent) = (0, 0));
    rejects(|w, e, _| (w.round, e.boundary.round) = (1, 1));
    rejects(|w, e, r| (w.gate, e.boundary.gate, r.gate) = (0, 0, 0));
    rejects(|w, e, _| (w.closure, e.boundary.closure) = (0, 0));
    rejects(|w, e, _| (w.context, e.boundary.context) = (Vec::new(), Vec::new()));
    rejects(|_, e, r| (e.pin.reference, r.pin.reference) = (Vec::new(), Vec::new()));
    rejects(|_, e, r| (e.pin.digest, r.pin.digest) = (0, 0));
    rejects(|_, e, r| (e.repository, r.repository) = (0, 0));
    rejects(|_, e, r| (e.scope, r.scope) = (0, 0));
    rejects(|_, e, r| (e.definition, r.definition) = (Vec::new(), Vec::new()));
    rejects(|_, _, r| r.subject.clear());
    rejects(|_, _, r| r.inputs = None);
}

#[test]
fn bind_exit_requires_consistent_checked_repository_command() {
    rejects(|_, e, _| e.mechanical = false);
    rejects(|_, _, r| r.mechanical = false);
    rejects(|_, _, r| r.record_subject = true);
    rejects(|_, _, r| r.cross_repo_scope = true);
    for standing in [
        Standing::Checked(State::Open),
        Standing::Checked(State::Stale),
        Standing::Attested,
        Standing::Waived,
    ] {
        rejects(|_, e, _| e.standing = standing);
    }
    for (state, answer) in [
        (State::Satisfied, Outcome::Pass),
        (State::Failed, Outcome::Fail),
        (State::Unknown, Outcome::Unknown),
    ] {
        for outcome in [Outcome::Pass, Outcome::Fail, Outcome::Unknown] {
            let mut e = event();
            e.standing = Standing::Checked(state);
            let mut r = receipt();
            r.outcome = outcome;
            let got = bind_exit(Some(boundary()), e, r, None);
            assert_eq!(
                got.map(|o| o.outcome),
                (answer == outcome).then_some(answer)
            );
        }
    }
}

#[test]
fn bind_exit_conflict_invalidates_either_read_even_if_the_other_filing_is_lost() {
    for (own, peer) in [(6, 9), (9, 6)] {
        let (mut e, mut r, mut other) = (event(), receipt(), pin());
        e.pin.digest = own;
        r.pin.digest = own;
        other.digest = peer;
        assert_eq!(
            bind_exit(Some(boundary()), e.clone(), r.clone(), Some(other.clone())),
            None
        );
        other.reference.push(1);
        assert!(bind_exit(Some(boundary()), e, r, Some(other)).is_some());
    }
}

#[test]
fn bind_exit_preserves_own_fields_and_only_withholds_inputs_for_missing_order() {
    let mut prev = event();
    prev.boundary.round = 2;
    let prior = bind_exit(Some(prev.boundary.clone()), prev, receipt(), Some(pin()));
    for inputs in [Vec::new(), b"[]".to_vec()] {
        let mut r = receipt();
        r.inputs = Some(inputs.clone());
        let current = bind_exit(Some(boundary()), event(), r, Some(pin()));
        assert_eq!(
            current,
            Some(Observation {
                round: 3,
                context: boundary().context,
                receipt: pin().reference,
                subject: b"snapshot".to_vec(),
                inputs: inputs.clone(),
                definition: b"checker".to_vec(),
                outcome: Outcome::Fail,
            })
        );
        let comparison = compare(prior.as_ref(), current.as_ref());
        let expected = if inputs.is_empty() {
            Delta::Unknown
        } else {
            Delta::Same
        };
        assert_eq!(
            comparison.map(|c| (c.reused, c.subject, c.inputs)),
            Some((true, Delta::Same, expected))
        );
    }
}

#[test]
fn bind_exit_comparison_uses_each_filings_join_and_never_bridges_a_missing_candidate() {
    let mut e = event();
    e.boundary.round = 2;
    let mut prev = receipt();
    prev.inputs = Some(b"[(TASK-1,old)]".to_vec());
    let mut next = event();
    next.pin = ReferencePin {
        reference: b"run/gates/rerun.json".to_vec(),
        digest: 9,
    };
    let mut r = receipt();
    r.pin = next.pin.clone();
    r.inputs = Some(b"[(TASK-1,new)]".to_vec());
    let prior = bind_exit(Some(e.boundary.clone()), e, prev, Some(next.pin.clone()));
    let current = bind_exit(Some(boundary()), next.clone(), r.clone(), Some(pin()));
    assert_eq!(
        compare(prior.as_ref(), current.as_ref()).map(|c| (c.reused, c.inputs, c.outcome)),
        Some((false, Delta::Changed, Delta::Same))
    );
    r.candidate_count = 0;
    let missing = bind_exit(Some(boundary()), next, r, Some(pin()));
    assert_eq!(compare(prior.as_ref(), missing.as_ref()), None);
}
