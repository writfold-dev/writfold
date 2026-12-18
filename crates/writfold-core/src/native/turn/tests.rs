//! Every input sequence up to a fixed length, checked against the laws in
//! the module documentation. The theorems in `proofs/Calculus/Turn.lean` hold
//! for every length and identity; these keep the Rust tests honest on their own.
use super::*;
use alloc::{vec, vec::Vec};

const LIMIT: u8 = 2;
const A: CallId = CallId(1);
const B: CallId = CallId(2);
const IDLE: Turn = Turn {
    phase: Phase::Idle,
    blocked: 0,
};

fn at(phase: Phase) -> Turn {
    Turn { phase, blocked: 0 }
}

fn inputs() -> Vec<Input> {
    let mut all = vec![Input::Prompt, Input::Done, Input::Expired, Input::Interrupt];
    for decision in [Decision::Pass, Decision::Deny, Decision::Ask] {
        all.push(Input::Prompted(decision));
        all.push(Input::StopJudged(decision));
        for call in [A, B] {
            all.push(Input::Judged(call, decision));
        }
    }
    for call in [A, B] {
        all.push(Input::Wants(call));
        all.push(Input::Returned(call));
        all.push(Input::Recorded(call));
    }
    all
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
    let earlier = |wanted: Output| trace.iter().rev().skip(1).any(|row| row.output == wanted);
    match last.output {
        Output::Dispatch(call) => {
            assert_eq!(last.input, Input::Judged(call, Decision::Pass));
            assert_eq!(last.before.phase, Phase::Judging(call));
        }
        Output::Release(call) => {
            assert_eq!(last.input, Input::Recorded(call));
            assert!(earlier(Output::Record(call)), "released without a record");
            assert!(
                earlier(Output::Dispatch(call)),
                "released without a dispatch"
            );
        }
        Output::Record(call) => assert_eq!(last.input, Input::Returned(call)),
        Output::Refuse(call) => assert_eq!(last.before.phase, Phase::Judging(call)),
        Output::End(Ended::Settled) => {
            assert_eq!(last.input, Input::StopJudged(Decision::Pass));
        }
        Output::End(Ended::Interrupted) => assert_eq!(last.input, Input::Interrupt),
        Output::Reject
        | Output::JudgePrompt
        | Output::Request
        | Output::Judge(_)
        | Output::AskOperator(_)
        | Output::JudgeStop
        | Output::Continue
        | Output::End(Ended::Unsettled | Ended::Declined | Ended::Held) => {}
    }
    let since_prompt = trace
        .iter()
        .rev()
        .take_while(|row| row.input != Input::Prompt)
        .filter(|row| row.output == Output::Continue)
        .count();
    assert!(
        since_prompt <= usize::from(LIMIT),
        "stop continued past its bound"
    );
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
fn every_sequence_of_seven_inputs_keeps_the_laws() {
    explore(IDLE, &mut Vec::new(), 6, &inputs());
}

#[test]
fn a_judged_call_is_dispatched_or_refused_or_the_turn_ends() {
    let turn = at(Phase::Judging(A));
    for input in inputs() {
        let (next, output) = step(turn, input, LIMIT);
        let answered = matches!(
            output,
            Output::Dispatch(call) | Output::Refuse(call) | Output::AskOperator(call) if call == A
        );
        let ended = output == Output::End(Ended::Interrupted);
        let kept = output == Output::Reject && next == turn;
        assert!(answered || ended || kept, "{input:?} gave {output:?}");
    }
}

#[test]
fn an_interrupt_ends_every_turn_in_progress() {
    let phases = [
        Phase::Opening,
        Phase::Model,
        Phase::Judging(A),
        Phase::Running(A),
        Phase::Settling(A),
        Phase::Stopping,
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
    let script = [
        (Input::Prompt, Output::JudgePrompt),
        (Input::Prompted(Decision::Pass), Output::Request),
        (Input::Wants(A), Output::Judge(A)),
        (Input::Judged(A, Decision::Pass), Output::Dispatch(A)),
        (Input::Returned(A), Output::Record(A)),
        (Input::Recorded(A), Output::Release(A)),
        (Input::Wants(B), Output::Judge(B)),
        (Input::Judged(B, Decision::Deny), Output::Refuse(B)),
        (Input::Done, Output::JudgeStop),
        (Input::StopJudged(Decision::Deny), Output::Continue),
        (Input::Done, Output::JudgeStop),
        (
            Input::StopJudged(Decision::Pass),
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
