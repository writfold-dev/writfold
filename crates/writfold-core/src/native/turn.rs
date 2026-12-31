//! One agent's turn as a step machine: which command follows which event
//! (#464, `proofs/Calculus/Turn.lean`). The harness engine may only do
//! what [`step`] answers; it holds no other decision about a turn.
//!
//! Every wait on a site carries a [`Consult`] token the host assigned when
//! the wait began, and an answer or a deadline counts only for the token
//! it names (#465, #483): a late verdict about a consult the turn has
//! moved past changes nothing (the stale verdict `spec/HarnessSite.tla`
//! refuted as `AsShipped`).
//!
//! Laws (each a theorem in `Calculus.Turn`, linked by `step_implements`):
//! - `dispatch_needs_pass`: `Dispatch(c)` answers only `Judged(k, Pass)`
//!   while `c` is being judged under consult `k`, or `Answered(k, true)`
//!   while the operator is asked about `c` under the same `k`.
//! - `asking_needs_ask`: the phase `Asking(c, k)` is entered only by
//!   `Judged(k, Ask)` while `c` is judged under `k`, or by `Reask(c, k)`
//!   while `c` is dispatched and has not started (#1429).
//! - `reask_leaves_running`, `asking_never_returns`: re-asking a dispatched
//!   call leaves `Running` for `Asking(c, k)`, and while a call's box is
//!   open no return is accepted: a call is never both asked about and running.
//! - `approval_names_its_call`: an `Answered(k', _)` for another token, or
//!   in any phase but `Asking(_, k')`, changes nothing.
//! - `approval_spent`: an approval dispatches once; the call is then
//!   running, and the same approval is rejected.
//! - `refused_answer_refuses`: a refusal, the deadline and an interrupt
//!   leave `Asking` without a dispatch.
//! - `approval_meets_nothing`: an answer records nothing, releases nothing
//!   and settles nothing.
//! - `release_needs_record`: `Release(c)` answers only `Recorded(c)` while
//!   `c` is settling; in every trace the last two answers before it that
//!   are not `Reject` are `Record(c, _)` and then `Dispatch(c)`.
//! - `every_call_answered`: a call being judged leaves that phase only by
//!   `Dispatch`, `Refuse` or the turn's end, and its deadline refuses it.
//! - `undecided_never_passes`: `Expired`, `Ask` or another call's verdict
//!   never gives `Dispatch`, `Release`, `Request` or a settled end.
//! - `verdict_needs_token`: a verdict or a deadline whose token is not the
//!   one awaited changes nothing.
//! - `end_needs_stop`: `End(Settled)` answers only `StopJudged(k, Pass)`.
//! - `stop_bounded`: one turn continues past a blocked stop at most
//!   `limit` times, whatever happens between.
//! - `carried_ends_unsettled`, `carried_never_settles`: a stop refused only
//!   for what the last turn already ended owing ends the turn at once, never
//!   settled (#916); `fresh_keeps_its_bound`: any other refusal continues
//!   it as long as the bound allows.
//! - `carried_iff`: a refusal is carried only when it names something and
//!   the last turn ended owing every part of it.
//! - `interrupt_ends`: an interrupt ends any turn in progress.
//! - `reject_identity`: an input that does not fit the phase changes
//!   nothing.
use crate::guard::Decision;

/// One requested tool call, unique within a session. The host assigns it;
/// a model never chooses one.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct CallId(pub u64);

/// One wait on a site, unique within a session. The host assigns it when
/// the wait begins and every answer or deadline names it.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Consult(pub u64);

/// Where a turn is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    /// Nothing in progress.
    Idle,
    /// A prompt is at the prompt-submit site.
    Opening(Consult),
    /// A model request is in flight.
    Model,
    /// A call is at the pre-tool site.
    Judging(CallId, Consult),
    /// The pre-tool site asked: the operator is being asked about this
    /// exact call, under the token of the same wait.
    Asking(CallId, Consult),
    /// A call was dispatched and has not returned.
    Running(CallId),
    /// A call returned and is at the post-tool site.
    Settling(CallId, Consult),
    /// The model ended its turn and the stop site is being asked.
    Stopping(Consult),
}

/// A turn: its phase and how often its stop was blocked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Turn {
    pub phase: Phase,
    pub blocked: u8,
}

/// What happened. An input that begins a wait carries the wait's fresh
/// token; an answer or a deadline names the token it answers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Input {
    Prompt(Consult),
    Prompted(Consult, Decision),
    Wants(CallId, Consult),
    Judged(Consult, Decision),
    /// The operator answered the question the wait named: true allows
    /// the call, false refuses it.
    Answered(Consult, bool),
    /// A dispatched call that has not started now needs the operator's
    /// answer under a fresh wait token (#1429).
    Reask(CallId, Consult),
    Returned(CallId, Consult),
    Recorded(CallId),
    Done(Consult),
    StopJudged(Consult, Decision),
    /// The stop site refused, and only for what the agent's last turn
    /// already ended owing ([`carried`]).
    StopCarried(Consult),
    /// The site waited on under this token passed its deadline.
    Expired(Consult),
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

/// What the engine must do next. A command that begins a wait names its
/// token, so the engine sends it with the consult.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Output {
    /// The input does not fit the phase. Nothing changed.
    Reject,
    JudgePrompt(Consult),
    /// Send the next model request.
    Request,
    Judge(CallId, Consult),
    /// The operator must answer this exact call, under the same token.
    AskOperator(CallId, Consult),
    Dispatch(CallId),
    /// Give the model the refusal as the call's result, then continue.
    Refuse(CallId),
    Record(CallId, Consult),
    /// Give the model the recorded result, then continue.
    Release(CallId),
    JudgeStop(Consult),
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
fn judged(turn: Turn, call: CallId, wait: Consult, decision: Decision) -> (Turn, Output) {
    match decision {
        Decision::Pass => (at(turn, Phase::Running(call)), Output::Dispatch(call)),
        Decision::Deny => (at(turn, Phase::Model), Output::Refuse(call)),
        Decision::Ask => (
            at(turn, Phase::Asking(call, wait)),
            Output::AskOperator(call, wait),
        ),
    }
}

/// The prompt-submit site answered: only a pass sends the prompt.
fn prompted(turn: Turn, decision: Decision) -> (Turn, Output) {
    match decision {
        Decision::Pass => (at(turn, Phase::Model), Output::Request),
        Decision::Deny | Decision::Ask => ended(Ended::Declined),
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

/// Whether a refused stop owes only what the agent's last turn already
/// ended owing: `known` says it of each obligation the refusal names. A
/// refusal that names none is not carried.
pub fn carried(known: &[bool]) -> bool {
    if known.is_empty() {
        false
    } else {
        crate::plan::round::all_met(known)
    }
}

/// Nothing in progress: only a prompt starts a turn.
fn idle(turn: Turn, input: Input) -> (Turn, Output) {
    match input {
        Input::Prompt(wait) => (
            Turn {
                phase: Phase::Opening(wait),
                blocked: 0,
            },
            Output::JudgePrompt(wait),
        ),
        Input::Prompted(..)
        | Input::Wants(..)
        | Input::Judged(..)
        | Input::Answered(..)
        | Input::Reask(..)
        | Input::Returned(..)
        | Input::Recorded(_)
        | Input::Done(_)
        | Input::StopJudged(..)
        | Input::StopCarried(_)
        | Input::Expired(_)
        | Input::Interrupt => (turn, Output::Reject),
    }
}

/// The prompt is at the prompt-submit site under `wait`.
fn opening(turn: Turn, wait: Consult, input: Input) -> (Turn, Output) {
    match input {
        Input::Prompted(answered, decision) => {
            if answered.0 == wait.0 {
                prompted(turn, decision)
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Expired(answered) => {
            if answered.0 == wait.0 {
                ended(Ended::Declined)
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Interrupt => ended(Ended::Interrupted),
        Input::Prompt(_)
        | Input::Wants(..)
        | Input::Judged(..)
        | Input::Answered(..)
        | Input::Reask(..)
        | Input::Returned(..)
        | Input::Recorded(_)
        | Input::Done(_)
        | Input::StopJudged(..)
        | Input::StopCarried(_) => (turn, Output::Reject),
    }
}

/// A model request is in flight: it asks for a call or ends its turn.
fn model(turn: Turn, input: Input) -> (Turn, Output) {
    match input {
        Input::Wants(call, wait) => (
            at(turn, Phase::Judging(call, wait)),
            Output::Judge(call, wait),
        ),
        Input::Done(wait) => (at(turn, Phase::Stopping(wait)), Output::JudgeStop(wait)),
        Input::Interrupt => ended(Ended::Interrupted),
        Input::Prompt(_)
        | Input::Prompted(..)
        | Input::Judged(..)
        | Input::Answered(..)
        | Input::Reask(..)
        | Input::Returned(..)
        | Input::Recorded(_)
        | Input::StopJudged(..)
        | Input::StopCarried(_)
        | Input::Expired(_) => (turn, Output::Reject),
    }
}

/// `call` is at the pre-tool site under `wait`: only that consult's
/// verdict or deadline answers it.
fn judging(turn: Turn, call: CallId, wait: Consult, input: Input) -> (Turn, Output) {
    match input {
        Input::Judged(answered, decision) => {
            if answered.0 == wait.0 {
                judged(turn, call, wait, decision)
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Expired(answered) => {
            if answered.0 == wait.0 {
                (at(turn, Phase::Model), Output::Refuse(call))
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Interrupt => ended(Ended::Interrupted),
        Input::Prompt(_)
        | Input::Prompted(..)
        | Input::Wants(..)
        | Input::Answered(..)
        | Input::Reask(..)
        | Input::Returned(..)
        | Input::Recorded(_)
        | Input::Done(_)
        | Input::StopJudged(..)
        | Input::StopCarried(_) => (turn, Output::Reject),
    }
}

/// `call` is with the operator under `wait`: only that consult's answer
/// or deadline moves it on. An approval is spent here: it dispatches once
/// and leaves the phase.
fn asking(turn: Turn, call: CallId, wait: Consult, input: Input) -> (Turn, Output) {
    match input {
        Input::Answered(answered, approved) => {
            if answered.0 != wait.0 {
                (turn, Output::Reject)
            } else if approved {
                (at(turn, Phase::Running(call)), Output::Dispatch(call))
            } else {
                (at(turn, Phase::Model), Output::Refuse(call))
            }
        }
        Input::Expired(answered) => {
            if answered.0 == wait.0 {
                (at(turn, Phase::Model), Output::Refuse(call))
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Interrupt => ended(Ended::Interrupted),
        Input::Prompt(_)
        | Input::Prompted(..)
        | Input::Wants(..)
        | Input::Judged(..)
        | Input::Reask(..)
        | Input::Returned(..)
        | Input::Recorded(_)
        | Input::Done(_)
        | Input::StopJudged(..)
        | Input::StopCarried(_) => (turn, Output::Reject),
    }
}

/// `call` was dispatched: its own return moves it to settling, or a
/// re-check before start moves it back to asking (#1429).
fn running(turn: Turn, call: CallId, input: Input) -> (Turn, Output) {
    match input {
        Input::Returned(done, wait) => {
            if done.0 == call.0 {
                (
                    at(turn, Phase::Settling(call, wait)),
                    Output::Record(call, wait),
                )
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Reask(who, wait) => {
            if who.0 == call.0 {
                (
                    at(turn, Phase::Asking(call, wait)),
                    Output::AskOperator(call, wait),
                )
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Interrupt => ended(Ended::Interrupted),
        Input::Prompt(_)
        | Input::Prompted(..)
        | Input::Wants(..)
        | Input::Judged(..)
        | Input::Answered(..)
        | Input::Recorded(_)
        | Input::Done(_)
        | Input::StopJudged(..)
        | Input::StopCarried(_)
        | Input::Expired(_) => (turn, Output::Reject),
    }
}

/// `call` returned and is at the post-tool site under `wait`: its record
/// releases it, and that consult's deadline withholds it.
fn settling(turn: Turn, call: CallId, wait: Consult, input: Input) -> (Turn, Output) {
    match input {
        Input::Recorded(done) => {
            if done.0 == call.0 {
                (at(turn, Phase::Model), Output::Release(call))
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Expired(answered) => {
            if answered.0 == wait.0 {
                ended(Ended::Held)
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Interrupt => ended(Ended::Interrupted),
        Input::Prompt(_)
        | Input::Prompted(..)
        | Input::Wants(..)
        | Input::Judged(..)
        | Input::Answered(..)
        | Input::Reask(..)
        | Input::Returned(..)
        | Input::Done(_)
        | Input::StopJudged(..)
        | Input::StopCarried(_) => (turn, Output::Reject),
    }
}

/// The model ended its turn and the stop site is being asked under
/// `wait`; that consult's deadline counts as a refusal.
fn stopping(turn: Turn, wait: Consult, input: Input, limit: u8) -> (Turn, Output) {
    match input {
        Input::StopJudged(answered, decision) => {
            if answered.0 == wait.0 {
                stop(turn, decision, limit)
            } else {
                (turn, Output::Reject)
            }
        }
        Input::StopCarried(answered) => {
            if answered.0 == wait.0 {
                ended(Ended::Unsettled)
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Expired(answered) => {
            if answered.0 == wait.0 {
                stop(turn, Decision::Deny, limit)
            } else {
                (turn, Output::Reject)
            }
        }
        Input::Interrupt => ended(Ended::Interrupted),
        Input::Prompt(_)
        | Input::Prompted(..)
        | Input::Wants(..)
        | Input::Judged(..)
        | Input::Answered(..)
        | Input::Reask(..)
        | Input::Returned(..)
        | Input::Recorded(_)
        | Input::Done(_) => (turn, Output::Reject),
    }
}

/// The transition. `limit` bounds how often one turn may continue past a
/// blocked stop.
pub fn step(turn: Turn, input: Input, limit: u8) -> (Turn, Output) {
    match turn.phase {
        Phase::Idle => idle(turn, input),
        Phase::Opening(wait) => opening(turn, wait, input),
        Phase::Model => model(turn, input),
        Phase::Judging(call, wait) => judging(turn, call, wait, input),
        Phase::Asking(call, wait) => asking(turn, call, wait, input),
        Phase::Running(call) => running(turn, call, input),
        Phase::Settling(call, wait) => settling(turn, call, wait, input),
        Phase::Stopping(wait) => stopping(turn, wait, input, limit),
    }
}

pub mod op;
pub use op::{OpKind, OpRequest, OpStep, judge_op};

#[cfg(test)]
mod tests;
