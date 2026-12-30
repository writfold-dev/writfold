//! Every input sequence up to a fixed length, checked against the laws in
//! the module documentation. The theorems in `proofs/Calculus/Turn.lean` hold
//! for every length and identity; these keep the Rust tests honest on their own.
use super::*;
use alloc::{vec, vec::Vec};

const LIMIT: u8 = 2;
const A: CallId = CallId(1);
const B: CallId = CallId(2);
const K: Consult = Consult(1);
const L: Consult = Consult(2);
const IDLE: Turn = Turn {
    phase: Phase::Idle,
    blocked: 0,
};

fn at(phase: Phase) -> Turn {
    Turn { phase, blocked: 0 }
}

fn inputs() -> Vec<Input> {
    let mut all = vec![Input::Interrupt];
    for wait in [K, L] {
        all.push(Input::Prompt(wait));
        all.push(Input::Done(wait));
        all.push(Input::Expired(wait));
        all.push(Input::StopCarried(wait));
        for decision in [Decision::Pass, Decision::Deny, Decision::Ask] {
            all.push(Input::Prompted(wait, decision));
            all.push(Input::StopJudged(wait, decision));
            all.push(Input::Judged(wait, decision));
        }
        for approved in [false, true] {
            all.push(Input::Answered(wait, approved));
        }
        for call in [A, B] {
            all.push(Input::Wants(call, wait));
            all.push(Input::Reask(call, wait));
            all.push(Input::Returned(call, wait));
        }
    }
    for call in [A, B] {
        all.push(Input::Recorded(call));
    }
    all
}

/// The token a phase waits on, if it waits on a site or the operator.
fn awaited(phase: Phase) -> Option<Consult> {
    match phase {
        Phase::Opening(wait)
        | Phase::Judging(_, wait)
        | Phase::Asking(_, wait)
        | Phase::Settling(_, wait)
        | Phase::Stopping(wait) => Some(wait),
        Phase::Idle | Phase::Model | Phase::Running(_) => None,
    }
}

/// The token an answer or a deadline names, if it is one.
fn answers(input: Input) -> Option<Consult> {
    match input {
        Input::Prompted(wait, _)
        | Input::Judged(wait, _)
        | Input::StopJudged(wait, _)
        | Input::StopCarried(wait)
        | Input::Answered(wait, _)
        | Input::Expired(wait) => Some(wait),
        Input::Prompt(_)
        | Input::Wants(..)
        | Input::Reask(..)
        | Input::Returned(..)
        | Input::Recorded(_)
        | Input::Done(_)
        | Input::Interrupt => None,
    }
}

/// One accepted step of a trace.
#[derive(Clone, Copy)]
struct Row {
    before: Turn,
    input: Input,
    output: Output,
}

// Test-only: the quality audit reads this file without its `cfg(test)` parent.
#[cfg(test)]
fn check(trace: &[Row]) {
    let Some(last) = trace.last() else { return };
    let earlier =
        |wanted: &dyn Fn(Output) -> bool| trace.iter().rev().skip(1).any(|row| wanted(row.output));
    if let Some(token) = answers(last.input) {
        assert_eq!(
            awaited(last.before.phase),
            Some(token),
            "a stale answer moved the turn"
        );
    }
    match last.output {
        Output::Dispatch(call) => {
            assert_eq!(last.before.phase, phase_judging(call, last.input));
        }
        Output::Release(call) => {
            assert_eq!(last.input, Input::Recorded(call));
            assert!(
                earlier(&|o| matches!(o, Output::Record(c, _) if c == call)),
                "released without a record"
            );
            assert!(
                earlier(&|o| o == Output::Dispatch(call)),
                "released without a dispatch"
            );
        }
        Output::Record(call, _) => {
            assert!(matches!(last.input, Input::Returned(c, _) if c == call));
        }
        Output::Refuse(call) => {
            assert!(matches!(
                last.before.phase,
                Phase::Judging(c, _) | Phase::Asking(c, _) if c == call
            ));
        }
        Output::End(Ended::Settled) => {
            assert!(matches!(last.input, Input::StopJudged(_, Decision::Pass)));
        }
        Output::End(Ended::Interrupted) => assert_eq!(last.input, Input::Interrupt),
        Output::Reject
        | Output::JudgePrompt(_)
        | Output::Request
        | Output::Judge(..)
        | Output::AskOperator(..)
        | Output::JudgeStop(_)
        | Output::Continue
        | Output::End(Ended::Unsettled | Ended::Declined | Ended::Held) => {}
    }
    let since_prompt = trace
        .iter()
        .rev()
        .take_while(|row| !matches!(row.input, Input::Prompt(_)))
        .filter(|row| row.output == Output::Continue)
        .count();
    assert!(
        since_prompt <= usize::from(LIMIT),
        "stop continued past its bound"
    );
}

/// The only phase a dispatch of `call` may come from: judging it under the
/// token its passing verdict names, or asking about it under the token the
/// operator's approval names.
#[cfg(test)]
fn phase_judging(call: CallId, input: Input) -> Phase {
    match input {
        Input::Judged(wait, Decision::Pass) => Phase::Judging(call, wait),
        Input::Answered(wait, true) => Phase::Asking(call, wait),
        _ => Phase::Idle,
    }
}

#[cfg(test)]
fn explore(turn: Turn, trace: &mut Vec<Row>, left: usize, all: &[Input]) {
    for &input in all {
        let (next, output) = step(turn, input, LIMIT);
        if output == Output::Reject {
            assert_eq!(next, turn, "a rejected input changed the turn");
            continue;
        }
        trace.push(Row {
            before: turn,
            input,
            output,
        });
        check(trace);
        if left > 0 {
            explore(next, trace, left - 1, all);
        }
        trace.pop();
    }
}

#[test]
fn every_sequence_of_six_inputs_keeps_the_laws() {
    explore(IDLE, &mut Vec::new(), 5, &inputs());
}

#[test]
fn a_judged_call_is_dispatched_or_refused_or_the_turn_ends() {
    let turn = at(Phase::Judging(A, K));
    for input in inputs() {
        let (next, output) = step(turn, input, LIMIT);
        let answered = matches!(
            output,
            Output::Dispatch(call) | Output::Refuse(call) | Output::AskOperator(call, _) if call == A
        );
        // A question moves the call to the operator, never forward.
        if matches!(output, Output::AskOperator(..)) {
            assert_eq!(next.phase, Phase::Asking(A, K));
        }
        let ended = output == Output::End(Ended::Interrupted);
        let kept = output == Output::Reject && next == turn;
        assert!(answered || ended || kept, "{input:?} gave {output:?}");
    }
}

#[test]
fn an_answer_for_another_wait_changes_nothing() {
    let phases = [
        Phase::Opening(K),
        Phase::Judging(A, K),
        Phase::Asking(A, K),
        Phase::Settling(A, K),
        Phase::Stopping(K),
    ];
    for phase in phases {
        for input in inputs() {
            if answers(input) == Some(L) {
                assert_eq!(step(at(phase), input, LIMIT), (at(phase), Output::Reject));
            }
        }
    }
}

#[test]
fn a_late_prompt_verdict_does_not_open_the_next_turn() {
    let script = [
        (Input::Prompt(K), Output::JudgePrompt(K)),
        (Input::Interrupt, Output::End(Ended::Interrupted)),
        (Input::Prompt(L), Output::JudgePrompt(L)),
        (Input::Prompted(K, Decision::Pass), Output::Reject),
        (Input::Prompted(L, Decision::Pass), Output::Request),
    ];
    let mut turn = IDLE;
    for (input, expected) in script {
        let (next, output) = step(turn, input, LIMIT);
        assert_eq!(output, expected, "{input:?}");
        turn = next;
    }
}

#[test]
fn an_interrupt_ends_every_turn_in_progress() {
    let phases = [
        Phase::Opening(K),
        Phase::Model,
        Phase::Judging(A, K),
        Phase::Running(A),
        Phase::Settling(A, K),
        Phase::Stopping(K),
    ];
    for phase in phases {
        let (next, output) = step(at(phase), Input::Interrupt, LIMIT);
        assert_eq!((next, output), (IDLE, Output::End(Ended::Interrupted)));
    }
    let (_, idle) = step(IDLE, Input::Interrupt, LIMIT);
    assert_eq!(idle, Output::Reject);
}

#[test]
fn a_whole_turn_reaches_a_settled_end() {
    let k = |n| Consult(n);
    let script = [
        (Input::Prompt(k(1)), Output::JudgePrompt(k(1))),
        (Input::Prompted(k(1), Decision::Pass), Output::Request),
        (Input::Wants(A, k(2)), Output::Judge(A, k(2))),
        (Input::Judged(k(2), Decision::Pass), Output::Dispatch(A)),
        (Input::Returned(A, k(3)), Output::Record(A, k(3))),
        (Input::Recorded(A), Output::Release(A)),
        (Input::Wants(B, k(4)), Output::Judge(B, k(4))),
        (Input::Judged(k(4), Decision::Deny), Output::Refuse(B)),
        (Input::Done(k(5)), Output::JudgeStop(k(5))),
        (Input::StopJudged(k(5), Decision::Deny), Output::Continue),
        (Input::Done(k(6)), Output::JudgeStop(k(6))),
        (Input::StopJudged(k(5), Decision::Pass), Output::Reject),
        (Input::Expired(k(7)), Output::Reject),
        (
            Input::StopJudged(k(6), Decision::Pass),
            Output::End(Ended::Settled),
        ),
    ];
    let mut turn = IDLE;
    for (input, expected) in script {
        let (next, output) = step(turn, input, LIMIT);
        assert_eq!(output, expected, "{input:?}");
        turn = next;
    }
    assert_eq!(turn, IDLE);
}

#[test]
fn an_approval_dispatches_once_and_names_its_call() {
    let asking = at(Phase::Asking(A, K));
    assert_eq!(
        step(asking, Input::Answered(K, true), LIMIT),
        (at(Phase::Running(A)), Output::Dispatch(A))
    );
    // The same approval again finds the call running: nothing.
    let running = at(Phase::Running(A));
    assert_eq!(
        step(running, Input::Answered(K, true), LIMIT),
        (running, Output::Reject)
    );
    // Another consult's approval, or one outside Asking, changes nothing.
    assert_eq!(
        step(asking, Input::Answered(L, true), LIMIT),
        (asking, Output::Reject)
    );
    let judging = at(Phase::Judging(A, K));
    assert_eq!(
        step(judging, Input::Answered(K, true), LIMIT),
        (judging, Output::Reject)
    );
}

#[test]
fn a_refusal_a_deadline_or_an_interrupt_leaves_asking_without_a_dispatch() {
    let asking = at(Phase::Asking(A, K));
    for input in [Input::Answered(K, false), Input::Expired(K)] {
        assert_eq!(
            step(asking, input, LIMIT),
            (at(Phase::Model), Output::Refuse(A))
        );
    }
    assert_eq!(
        step(asking, Input::Interrupt, LIMIT),
        (IDLE, Output::End(Ended::Interrupted))
    );
}

#[test]
fn only_an_ask_enters_asking() {
    for input in inputs() {
        for phase in [
            Phase::Idle,
            Phase::Model,
            Phase::Judging(A, K),
            Phase::Running(A),
        ] {
            let (next, _) = step(at(phase), input, LIMIT);
            let entered = matches!(next.phase, Phase::Asking(..));
            let expected = (phase == Phase::Judging(A, K)
                && input == Input::Judged(K, Decision::Ask))
                || (phase == Phase::Running(A) && matches!(input, Input::Reask(A, _)));
            assert_eq!(entered, expected, "{phase:?} + {input:?}");
        }
    }
}

#[test]
fn reask_leaves_running_and_asking_rejects_returns() {
    let running = at(Phase::Running(A));
    let (asking, out) = step(running, Input::Reask(A, L), LIMIT);
    assert_eq!(
        (asking, out),
        (at(Phase::Asking(A, L)), Output::AskOperator(A, L))
    );
    assert_eq!(
        step(running, Input::Reask(B, L), LIMIT),
        (running, Output::Reject)
    );
    assert_eq!(
        step(asking, Input::Returned(A, K), LIMIT),
        (asking, Output::Reject)
    );
    assert_eq!(
        step(asking, Input::Answered(L, true), LIMIT),
        (running, Output::Dispatch(A))
    );
    assert_eq!(
        step(asking, Input::Answered(L, false), LIMIT),
        (at(Phase::Model), Output::Refuse(A))
    );
}

/// #916: a stop refused only for what the last turn ended owing.
#[test]
fn a_carried_refusal_ends_the_turn_and_any_other_keeps_its_bound() {
    for blocked in 0..=2 {
        let turn = Turn {
            phase: Phase::Stopping(K),
            blocked,
        };
        let (next, output) = step(turn, Input::StopCarried(K), 2);
        assert_eq!(
            (next.phase, output),
            (Phase::Idle, Output::End(Ended::Unsettled))
        );
        assert_eq!(step(turn, Input::StopCarried(L), 2), (turn, Output::Reject));
        let (_, output) = step(turn, Input::StopJudged(K, Decision::Deny), 2);
        let fresh = match blocked {
            2 => Output::End(Ended::Unsettled),
            _ => Output::Continue,
        };
        assert_eq!(output, fresh);
    }
    assert!(carried(&[true]) && carried(&[true, true]));
    assert!(!carried(&[]) && !carried(&[true, false]));
}
