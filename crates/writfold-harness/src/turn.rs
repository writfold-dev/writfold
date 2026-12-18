//! One agent's turn as a step machine: which command follows which event.
//!
//! **Stand-in for a proved kernel (#464).** This transition table is
//! decision logic. It is written in kernel style (no allocation, no
//! indexing, total) so that it moves unchanged to
//! `writfold_core::native::turn`, is translated by Charon/Aeneas and has
//! the laws below proved in `proofs/Calculus/Turn.lean` before the engine
//! is wired to a real model, a real tool or Core's policy. Until then it
//! is exercised only by mocks, and the tests here enumerate every short
//! input sequence against the same laws.
//!
//! TODO(#464): move to `crates/writfold-core/src/native/turn.rs`, prove
//! the laws, and replace this module with a re-export. TODO(#483): the
//! `Policy` port is answered by Core in process; until then by a mock.
//!
//! Laws (each is a test below and a theorem owed by #464):
//! - `dispatch_needs_pass`: `Dispatch(c)` is the answer only to
//!   `Judged(c, Pass)` while `c` is being judged.
//! - `release_needs_record`: `Release(c)` is the answer only to
//!   `Recorded(c)`, which is accepted only after `Returned(c)`, which is
//!   accepted only after `Dispatch(c)`.
//! - `every_call_answered`: a call being judged ends in exactly one of
//!   `Dispatch`, `Refuse` or the turn's end; it is never dropped.
//! - `end_needs_stop`: `End(Settled)` is the answer only to
//!   `StopJudged(Pass)`.
//! - `stop_bounded`: a turn continues past a blocked stop at most `limit`
//!   times.
//! - `interrupt_ends`: the operator's interrupt ends any turn in progress.
//! - `reject_identity`: an input that does not fit the phase changes
//!   nothing.
use crate::id::CallId;
use writfold_core::guard::Decision;

/// Where a turn is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    /// Nothing in progress.
    Idle,
    /// A prompt is at the prompt-submit site.
    Opening,
    /// A model request is in flight.
    Model,
    /// A call is at the pre-tool site.
    Judging(CallId),
    /// A call was dispatched and has not returned.
    Running(CallId),
    /// A call returned and is at the post-tool site.
    Settling(CallId),
    /// The model ended its turn and the stop site is being asked.
    Stopping,
}

/// A turn: its phase and how often its stop was blocked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Turn {
    pub phase: Phase,
    pub blocked: u8,
}

/// What happened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Input {
    Prompt,
    Prompted(Decision),
    Wants(CallId),
    Judged(CallId, Decision),
    Returned(CallId),
    Recorded(CallId),
    Done,
    StopJudged(Decision),
    /// The site being waited on passed its deadline.
    Expired,
    Interrupt,
}

/// How a turn ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ended {
    /// The stop site passed.
    Settled,
    /// The stop site still refused when its bound was spent.
    Unsettled,
    /// The prompt-submit site refused the prompt.
    Declined,
    /// A result could not be recorded, so it was withheld.
    Held,
    Interrupted,
}

/// What the engine must do next.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Output {
    /// The input does not fit the phase. Nothing changed.
    Reject,
    JudgePrompt,
    /// Send the next model request.
    Request,
    Judge(CallId),
    /// The operator must answer this exact call.
    AskOperator(CallId),
    Dispatch(CallId),
    /// Give the model the refusal as the call's result, then continue.
    Refuse(CallId),
    Record(CallId),
    /// Give the model the recorded result, then continue.
    Release(CallId),
    JudgeStop,
    /// The stop site refused: continue the turn with what is owed.
    Continue,
    End(Ended),
}

impl Turn {
    pub const IDLE: Turn = Turn {
        phase: Phase::Idle,
        blocked: 0,
    };

    fn at(self, phase: Phase) -> Turn {
        Turn {
            phase,
            blocked: self.blocked,
        }
    }
}

fn judged(turn: Turn, call: CallId, decision: Decision) -> (Turn, Output) {
    match decision {
        Decision::Pass => (turn.at(Phase::Running(call)), Output::Dispatch(call)),
        Decision::Deny => (turn.at(Phase::Model), Output::Refuse(call)),
        Decision::Ask => (turn, Output::AskOperator(call)),
    }
}

fn stop(turn: Turn, decision: Decision, limit: u8) -> (Turn, Output) {
    match decision {
        Decision::Pass => (Turn::IDLE, Output::End(Ended::Settled)),
        Decision::Deny | Decision::Ask => {
            if turn.blocked < limit {
                let next = Turn {
                    phase: Phase::Model,
                    blocked: turn.blocked.saturating_add(1),
                };
                (next, Output::Continue)
            } else {
                (Turn::IDLE, Output::End(Ended::Unsettled))
            }
        }
    }
}

/// The transition. `limit` bounds how often one turn may continue past a
/// blocked stop (Core's `site::block_again` has the same shape).
pub fn step(turn: Turn, input: Input, limit: u8) -> (Turn, Output) {
    match (turn.phase, input) {
        (Phase::Idle, Input::Prompt) => (Turn::IDLE.at(Phase::Opening), Output::JudgePrompt),
        (Phase::Idle, _) => (turn, Output::Reject),
        (_, Input::Interrupt) => (Turn::IDLE, Output::End(Ended::Interrupted)),
        (Phase::Opening, Input::Prompted(Decision::Pass)) => {
            (turn.at(Phase::Model), Output::Request)
        }
        (Phase::Opening, Input::Prompted(Decision::Deny | Decision::Ask) | Input::Expired) => {
            (Turn::IDLE, Output::End(Ended::Declined))
        }
        (Phase::Model, Input::Wants(call)) => (turn.at(Phase::Judging(call)), Output::Judge(call)),
        (Phase::Model, Input::Done) => (turn.at(Phase::Stopping), Output::JudgeStop),
        (Phase::Judging(call), Input::Judged(answered, decision)) if answered == call => {
            judged(turn, call, decision)
        }
        (Phase::Judging(call), Input::Expired) => (turn.at(Phase::Model), Output::Refuse(call)),
        (Phase::Running(call), Input::Returned(done)) if done == call => {
            (turn.at(Phase::Settling(call)), Output::Record(call))
        }
        (Phase::Settling(call), Input::Recorded(done)) if done == call => {
            (turn.at(Phase::Model), Output::Release(call))
        }
        (Phase::Settling(_), Input::Expired) => (Turn::IDLE, Output::End(Ended::Held)),
        (Phase::Stopping, Input::StopJudged(decision)) => stop(turn, decision, limit),
        (Phase::Stopping, Input::Expired) => stop(turn, Decision::Deny, limit),
        (
            Phase::Opening
            | Phase::Model
            | Phase::Judging(_)
            | Phase::Running(_)
            | Phase::Settling(_)
            | Phase::Stopping,
            _,
        ) => (turn, Output::Reject),
    }
}

#[cfg(test)]
mod tests;
