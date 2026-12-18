//! One agent's turn as a step machine: which command follows which event
//! (#464, `proofs/Calculus/Turn.lean`). The harness engine may only do
//! what [`step`] answers; it holds no other decision about a turn.
//!
//! Laws (each a theorem in `Calculus.Turn`, linked by `step_implements`):
//! - `dispatch_needs_pass`: `Dispatch(c)` answers only `Judged(c, Pass)`
//!   while `c` is being judged.
//! - `release_needs_record`: `Release(c)` answers only `Recorded(c)` while
//!   `c` is settling; in every trace the last two answers before it that
//!   are not `Reject` are `Record(c)` and then `Dispatch(c)`.
//! - `every_call_answered`: a call being judged leaves that phase only by
//!   `Dispatch`, `Refuse` or the turn's end, and its deadline refuses it.
//! - `undecided_never_passes`: `Expired`, `Ask` or another call's verdict
//!   never gives `Dispatch`, `Release`, `Request` or a settled end.
//! - `end_needs_stop`: `End(Settled)` answers only `StopJudged(Pass)`.
//! - `stop_bounded`: one turn continues past a blocked stop at most
//!   `limit` times, whatever happens between.
//! - `interrupt_ends`: an interrupt ends any turn in progress.
//! - `reject_identity`: an input that does not fit the phase changes
//!   nothing.
use crate::guard::Decision;

/// One requested tool call, unique within a session. The host assigns it;
/// a model never chooses one.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CallId(pub u64);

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

/// The same turn in another phase.
fn at(turn: Turn, phase: Phase) -> Turn {
    Turn {
        phase,
        blocked: turn.blocked,
    }
}

/// The turn ended: nothing is in progress and the stop count starts again.
fn ended(how: Ended) -> (Turn, Output) {
    (
        Turn {
            phase: Phase::Idle,
            blocked: 0,
        },
        Output::End(how),
    )
}

/// The pre-tool site answered the call being judged.
fn judged(turn: Turn, call: CallId, decision: Decision) -> (Turn, Output) {
    match decision {
        Decision::Pass => (at(turn, Phase::Running(call)), Output::Dispatch(call)),
        Decision::Deny => (at(turn, Phase::Model), Output::Refuse(call)),
        Decision::Ask => (turn, Output::AskOperator(call)),
    }
}

/// The stop site answered. A refusal continues the turn while the bound
/// allows (Core's `site::block_again` has the same shape).
fn stop(turn: Turn, decision: Decision, limit: u8) -> (Turn, Output) {
    match decision {
        Decision::Pass => ended(Ended::Settled),
        Decision::Deny | Decision::Ask => {
            if turn.blocked < limit {
                let next = Turn {
                    phase: Phase::Model,
                    blocked: turn.blocked + 1,
                };
                (next, Output::Continue)
            } else {
                ended(Ended::Unsettled)
            }
        }
    }
}

/// Nothing in progress: only a prompt starts a turn.
fn idle(turn: Turn, input: Input) -> (Turn, Output) {
    match input {
        Input::Prompt => (
            Turn {
                phase: Phase::Opening,
                blocked: 0,
            },
            Output::JudgePrompt,
        ),
        Input::Prompted(_)
        | Input::Wants(_)
        | Input::Judged(..)
        | Input::Returned(_)
        | Input::Recorded(_)
        | Input::Done
        | Input::StopJudged(_)
        | Input::Expired
        | Input::Interrupt => (turn, Output::Reject),
    }
}

/// The prompt is at the prompt-submit site.
fn opening(turn: Turn, input: Input) -> (Turn, Output) {
    match input {
        Input::Prompted(Decision::Pass) => (at(turn, Phase::Model), Output::Request),
        Input::Prompted(Decision::Deny | Decision::Ask) | Input::Expired => ended(Ended::Declined),
        Input::Interrupt => ended(Ended::Interrupted),
        Input::Prompt
        | Input::Wants(_)
        | Input::Judged(..)
        | Input::Returned(_)
        | Input::Recorded(_)
        | Input::Done
        | Input::StopJudged(_) => (turn, Output::Reject),
    }
}

/// A model request is in flight: it asks for a call or ends its turn.
fn model(turn: Turn, input: Input) -> (Turn, Output) {
    match input {
        Input::Wants(call) => (at(turn, Phase::Judging(call)), Output::Judge(call)),
        Input::Done => (at(turn, Phase::Stopping), Output::JudgeStop),
        Input::Interrupt => ended(Ended::Interrupted),
        Input::Prompt
        | Input::Prompted(_)
        | Input::Judged(..)
        | Input::Returned(_)
        | Input::Recorded(_)
        | Input::StopJudged(_)
        | Input::Expired => (turn, Output::Reject),
    }
}

/// `call` is at the pre-tool site: only its own verdict or the deadline
/// answers it.
fn judging(turn: Turn, call: CallId, input: Input) -> (Turn, Output) {
    match input {
        Input::Judged(answered, decision) => {
            if answered.0 == call.0 {
                judged(turn, call, decision)
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Expired => (at(turn, Phase::Model), Output::Refuse(call)),
        Input::Interrupt => ended(Ended::Interrupted),
        Input::Prompt
        | Input::Prompted(_)
        | Input::Wants(_)
        | Input::Returned(_)
        | Input::Recorded(_)
        | Input::Done
        | Input::StopJudged(_) => (turn, Output::Reject),
    }
}

/// `call` was dispatched: only its own return moves it on.
fn running(turn: Turn, call: CallId, input: Input) -> (Turn, Output) {
    match input {
        Input::Returned(done) => {
            if done.0 == call.0 {
                (at(turn, Phase::Settling(call)), Output::Record(call))
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Interrupt => ended(Ended::Interrupted),
        Input::Prompt
        | Input::Prompted(_)
        | Input::Wants(_)
        | Input::Judged(..)
        | Input::Recorded(_)
        | Input::Done
        | Input::StopJudged(_)
        | Input::Expired => (turn, Output::Reject),
    }
}

/// `call` returned and is at the post-tool site: its record releases it,
/// and a record that cannot be written withholds it.
fn settling(turn: Turn, call: CallId, input: Input) -> (Turn, Output) {
    match input {
        Input::Recorded(done) => {
            if done.0 == call.0 {
                (at(turn, Phase::Model), Output::Release(call))
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Expired => ended(Ended::Held),
        Input::Interrupt => ended(Ended::Interrupted),
        Input::Prompt
        | Input::Prompted(_)
        | Input::Wants(_)
        | Input::Judged(..)
        | Input::Returned(_)
        | Input::Done
        | Input::StopJudged(_) => (turn, Output::Reject),
    }
}

/// The model ended its turn and the stop site is being asked; its
/// deadline counts as a refusal.
fn stopping(turn: Turn, input: Input, limit: u8) -> (Turn, Output) {
    match input {
        Input::StopJudged(decision) => stop(turn, decision, limit),
        Input::Expired => stop(turn, Decision::Deny, limit),
        Input::Interrupt => ended(Ended::Interrupted),
        Input::Prompt
        | Input::Prompted(_)
        | Input::Wants(_)
        | Input::Judged(..)
        | Input::Returned(_)
        | Input::Recorded(_)
        | Input::Done => (turn, Output::Reject),
    }
}

/// The transition. `limit` bounds how often one turn may continue past a
/// blocked stop.
pub fn step(turn: Turn, input: Input, limit: u8) -> (Turn, Output) {
    match turn.phase {
        Phase::Idle => idle(turn, input),
        Phase::Opening => opening(turn, input),
        Phase::Model => model(turn, input),
        Phase::Judging(call) => judging(turn, call, input),
        Phase::Running(call) => running(turn, call, input),
        Phase::Settling(call) => settling(turn, call, input),
        Phase::Stopping => stopping(turn, input, limit),
    }
}

#[cfg(test)]
mod tests;
