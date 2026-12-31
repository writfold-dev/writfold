//! Every input sequence up to a fixed length over a two-call and a
//! three-call step, checked against the laws in the module documentation,
//! and every order in which three calls finish. The theorems in
//! `proofs/Calculus/Batch.lean` hold for every length and identity.
use super::*;
use crate::guard::Decision;
use alloc::{vec, vec::Vec};

const LIMIT: usize = 3;
const K: turn::Consult = turn::Consult(7);

fn id(n: u64) -> CallId {
    CallId(n)
}

fn consult(pos: usize) -> turn::Consult {
    turn::Consult(10 + pos as u64)
}

#[cfg(test)]
fn opened(n: usize) -> Batch {
    let (batch, out) = step(empty(), Input::Open(n), LIMIT);
    assert_eq!(out, Output::Opened);
    batch
}

fn run(batch: Batch, input: Input) -> (Batch, Output) {
    step(batch, input, LIMIT)
}

/// Announce, judge, dispatch, return and record every call, then pump.
#[cfg(test)]
fn announce(mut batch: Batch, n: usize) -> Batch {
    for pos in 0..n {
        let wants = turn::Input::Wants(id(pos as u64), consult(pos));
        let (next, out) = run(batch, Input::Call(pos, wants));
        assert_eq!(
            out,
            Output::Call(turn::Output::Judge(id(pos as u64), consult(pos)))
        );
        batch = next;
    }
    batch
}

/// The two inputs that take a call at `pos` one step on, in order.
fn life(pos: usize) -> [turn::Input; 3] {
    let call = id(pos as u64);
    [
        turn::Input::Judged(consult(pos), Decision::Pass),
        turn::Input::Returned(call, consult(pos + 20)),
        turn::Input::Recorded(call),
    ]
}

/// Pump `Next` until it waits or asks for the model; the calls released.
fn pump(mut batch: Batch) -> (Batch, Vec<CallId>, Output) {
    let mut released = vec![];
    loop {
        let (next, out) = run(batch, Input::Next);
        batch = next;
        match out {
            Output::Release(call) => released.push(call),
            other => return (batch, released, other),
        }
    }
}

/// Run `order` (positions, each three times: judged, returned, recorded)
/// and pump after every input; the released calls in release order.
#[cfg(test)]
fn finish_in(order: &[usize]) -> Vec<CallId> {
    let n = order.len();
    let mut batch = announce(opened(n), n);
    let mut released = vec![];
    let mut seen = [0usize; MAX_CALLS];
    for &pos in order {
        for _ in 0..3 {
            let input = life(pos)[seen[pos]];
            seen[pos] += 1;
            let (next, out) = run(batch, Input::Call(pos, input));
            assert_ne!(out, Output::Reject);
            let (next, more, last) = pump(next);
            released.extend(more);
            assert!(last == Output::Wait || last == Output::Request);
            batch = next;
        }
    }
    assert_eq!(pump(batch).2, Output::Reject, "a finished step is empty");
    released
}

#[test]
fn release_is_call_order_whatever_finished_first() {
    let want = vec![id(0), id(1), id(2)];
    let orders: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for order in orders {
        assert_eq!(finish_in(&order), want, "order {order:?}");
    }
}

#[test]
fn interleaved_calls_give_the_same_request() {
    let mut batch = announce(opened(2), 2);
    for (pos, input) in [(1, 0), (0, 0), (1, 1), (1, 2), (0, 1), (0, 2)] {
        batch = run(batch, Input::Call(pos, life(pos)[input])).0;
    }
    let (done, released, last) = pump(batch);
    assert_eq!(released, vec![id(0), id(1)]);
    assert_eq!((done, last), (empty(), Output::Request));
}

#[test]
fn request_waits_for_every_call() {
    let mut batch = announce(opened(2), 2);
    for input in life(0) {
        batch = run(batch, Input::Call(0, input)).0;
    }
    let (batch, released, last) = pump(batch);
    assert_eq!((released, last), (vec![id(0)], Output::Wait));
    assert_eq!(run(batch, Input::Next).1, Output::Wait);
}

#[test]
fn a_refused_call_is_released_in_its_place() {
    let mut batch = announce(opened(2), 2);
    let deny = turn::Input::Judged(consult(1), Decision::Deny);
    let (next, out) = run(batch, Input::Call(1, deny));
    assert_eq!(out, Output::Answered(id(1)));
    batch = next;
    assert_eq!(pump(batch).2, Output::Wait, "call 0 is first in order");
    for input in life(0) {
        batch = run(batch, Input::Call(0, input)).0;
    }
    let (_, released, last) = pump(batch);
    assert_eq!((released, last), (vec![id(0), id(1)], Output::Request));
}

#[test]
fn an_oversized_step_is_refused_whole() {
    for n in [LIMIT + 1, MAX_CALLS, MAX_CALLS + 1, usize::MAX] {
        assert_eq!(run(empty(), Input::Open(n)), (empty(), Output::Oversized));
    }
    assert_eq!(run(empty(), Input::Open(0)), (empty(), Output::Reject));
    assert_eq!(
        step(empty(), Input::Open(MAX_CALLS + 1), 99).1,
        Output::Oversized
    );
    assert_eq!(step(empty(), Input::Open(MAX_CALLS), 99).1, Output::Opened);
    assert_eq!(run(empty(), Input::Open(LIMIT)).1, Output::Opened);
}

#[test]
fn an_interrupt_closes_every_open_call() {
    let mut batch = announce(opened(3), 3);
    batch = run(batch, Input::Call(1, life(1)[0])).0;
    let (done, out) = run(batch, Input::Interrupt);
    assert_eq!(out, Output::End(Ended::Interrupted));
    assert_eq!(done, empty());
    assert_eq!(run(empty(), Input::Interrupt).1, Output::Reject);
}

fn inputs(n: usize) -> Vec<Input> {
    let mut all = vec![
        Input::Next,
        Input::Interrupt,
        Input::Open(n),
        Input::Open(MAX_CALLS + 1),
    ];
    for pos in 0..=n {
        for wait in [K, consult(pos)] {
            all.push(Input::Call(pos, turn::Input::Wants(id(pos as u64), wait)));
            all.push(Input::Call(
                pos,
                turn::Input::Returned(id(pos as u64), wait),
            ));
            all.push(Input::Call(pos, turn::Input::Expired(wait)));
            for decision in [Decision::Pass, Decision::Deny, Decision::Ask] {
                all.push(Input::Call(pos, turn::Input::Judged(wait, decision)));
            }
        }
        all.push(Input::Call(pos, turn::Input::Recorded(id(pos as u64))));
    }
    all
}

/// What no reachable batch may show, whatever order the inputs came in.
#[cfg(test)]
fn check(before: Batch, input: Input, after: Batch, out: Output) {
    assert!(
        after.size <= LIMIT,
        "within the limit, which is within the capacity"
    );
    assert!(after.released <= after.size);
    for (pos, slot) in after.slots.iter().enumerate() {
        if pos >= after.size {
            assert_eq!(*slot, Slot::Open);
        } else if pos < after.released {
            assert!(matches!(slot, Slot::Answered(_)));
        }
    }
    match out {
        Output::Request => assert!(after == empty() && before.released == before.size),
        Output::Release(call) => {
            assert_eq!(before.slots[before.released], Slot::Answered(call));
            assert_eq!(after.released, before.released + 1);
        }
        Output::Reject => assert_eq!(after, before),
        Output::Oversized => {
            assert_eq!(after, before);
            assert!(matches!(input, Input::Open(n) if n > LIMIT || n > MAX_CALLS));
        }
        Output::Opened | Output::Call(_) | Output::Answered(_) | Output::Wait => {}
        Output::End(_) => assert_eq!(after, empty()),
    }
}

fn walk(batch: Batch, depth: usize, all: &[Input]) {
    if depth == 0 {
        return;
    }
    for &input in all {
        let (after, out) = run(batch, input);
        check(batch, input, after, out);
        walk(after, depth - 1, all);
    }
}

#[test]
fn every_short_trace_obeys_the_laws() {
    let all = inputs(2);
    walk(empty(), 5, &all);
    let wide = inputs(3);
    walk(opened(3), 3, &wide);
}

#[test]
fn apart_requires_disjoint_cells_box_and_verdict_reads() {
    assert!(apart(false, false, false, false, false, false, false));
    assert!(!apart(true, false, false, false, false, false, false));
    assert!(!apart(false, true, false, false, false, false, false));
    assert!(!apart(false, false, true, false, false, false, false));
    assert!(!apart(false, false, false, true, false, false, false));
    assert!(!apart(false, false, false, false, true, false, false));
    assert!(!apart(false, false, false, false, false, true, false));
    assert!(!apart(false, false, false, false, false, false, true));
}
