//! Several calls in one model step (#523, `proofs/Calculus/Batch.lean`).
//! A model step may ask for several calls. Each is judged, dispatched,
//! recorded and answered by the very machine one call already obeys
//! ([`turn::step`], so every law of `Calculus.Turn` holds per call), and the
//! next model request is sent only when every call of the step is answered,
//! with the answers released in the order the model wrote the calls,
//! whatever order they finished in.
//!
//! A batch is `size` slots; a call lives at one position for its whole life.
//! Every input but [`Input::Open`] and [`Input::Next`] names a position.
//! The host pumps [`Input::Next`] after every answer until it gets
//! [`Output::Wait`] or [`Output::Request`].
//!
//! Laws (each a theorem in `Calculus.Batch`, linked by `step_implements`):
//! - the per-call laws of `Calculus.Turn`, restated at a position:
//!   `dispatch_needs_pass`, `release_needs_record`, `every_call_answered`,
//!   `undecided_never_passes`, `verdict_needs_token`.
//! - `request_needs_all_answered`: `Request` is output only when no call of
//!   the step is judged, running or settling.
//! - `release_in_call_order`: calls are released at positions 0, 1, 2, ...
//!   and two batches whose calls stand alike and are fully released have
//!   released the same calls, for every arrival order.
//! - `interrupt_ends`: an interrupt closes every open call of the batch.
//! - `batch_bounded`: a step with more calls than the limit is refused
//!   whole, never truncated.
use super::turn::{self, CallId, Ended, Phase, Turn};

/// The most calls one model step may hold, whatever the limit says.
pub const MAX_CALLS: usize = 32;

/// One position of a batch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Slot {
    /// Not asked for yet (or no batch).
    Open,
    /// The call is at the pre-tool site, running or at the post-tool site.
    Live(Phase),
    /// The call is answered; its result waits for its turn to be released.
    Answered(CallId),
}

/// One model step's calls: how many, how many were released and each one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Batch {
    pub size: usize,
    pub released: usize,
    pub slots: [Slot; MAX_CALLS],
}

/// What happened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Input {
    /// The model step asks for this many calls.
    Open(usize),
    /// What happened to the call at this position.
    Call(usize, turn::Input),
    /// Release the next answer in call order, or ask the model again.
    Next,
    Interrupt,
}

/// What the engine must do next.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Output {
    /// The input does not fit. Nothing changed.
    Reject,
    /// The step is accepted: its calls may be announced.
    Opened,
    /// The step asked for more calls than allowed: refused whole.
    Oversized,
    /// A call's own answer: judge, ask, dispatch or record it.
    Call(turn::Output),
    /// The call is answered; the engine keeps its result for its turn.
    Answered(CallId),
    /// Give the model this call's result: every earlier call was released.
    Release(CallId),
    /// The next call in order is not answered yet.
    Wait,
    /// Every call is answered and released: send the next model request.
    Request,
    End(Ended),
}

/// No step in progress.
pub fn empty() -> Batch {
    Batch {
        size: 0,
        released: 0,
        slots: [Slot::Open; MAX_CALLS],
    }
}

/// The step asks for `n` calls: accepted when it is not empty, within the
/// limit and the capacity, and no step is in progress.
fn open(batch: Batch, n: usize, limit: usize) -> (Batch, Output) {
    if batch.size != 0 || n == 0 {
        (batch, Output::Reject)
    } else if n > limit || n > MAX_CALLS {
        (batch, Output::Oversized)
    } else {
        let next = Batch {
            size: n,
            released: 0,
            slots: [Slot::Open; MAX_CALLS],
        };
        (next, Output::Opened)
    }
}

/// The batch with one position set.
fn put(mut batch: Batch, pos: usize, slot: Slot) -> Batch {
    if pos < MAX_CALLS {
        batch.slots[pos] = slot;
    }
    batch
}

/// One call's own machine moves; the batch keeps the position it lands in.
fn delegate(batch: Batch, pos: usize, phase: Phase, input: turn::Input) -> (Batch, Output) {
    let (next, out) = turn::step(Turn { phase, blocked: 0 }, input, 0);
    match out {
        turn::Output::Reject => (batch, Output::Reject),
        turn::Output::End(how) => (empty(), Output::End(how)),
        turn::Output::Refuse(call) | turn::Output::Release(call) => (
            put(batch, pos, Slot::Answered(call)),
            Output::Answered(call),
        ),
        turn::Output::Judge(..)
        | turn::Output::AskOperator(..)
        | turn::Output::Dispatch(_)
        | turn::Output::Record(..) => (put(batch, pos, Slot::Live(next.phase)), Output::Call(out)),
        turn::Output::JudgePrompt(_)
        | turn::Output::Request
        | turn::Output::JudgeStop(_)
        | turn::Output::Continue => (batch, Output::Reject),
    }
}

/// Something happened to the call at `pos`.
fn call(batch: Batch, pos: usize, input: turn::Input) -> (Batch, Output) {
    if batch.size == 0 || batch.size > MAX_CALLS || pos >= batch.size {
        return (batch, Output::Reject);
    }
    let slot = batch.slots[pos];
    match slot {
        Slot::Answered(_) => (batch, Output::Reject),
        Slot::Open => match input {
            turn::Input::Wants(..) => delegate(batch, pos, Phase::Model, input),
            turn::Input::Prompt(..)
            | turn::Input::Prompted(..)
            | turn::Input::Judged(..)
            | turn::Input::Answered(..)
            | turn::Input::Reask(..)
            | turn::Input::Returned(..)
            | turn::Input::Recorded(..)
            | turn::Input::Done(..)
            | turn::Input::StopJudged(..)
            | turn::Input::StopCarried(_)
            | turn::Input::Expired(..)
            | turn::Input::Interrupt => (batch, Output::Reject),
        },
        Slot::Live(phase) => delegate(batch, pos, phase, input),
    }
}

/// The next position in call order: released when answered, else waited for;
/// past the last one the model is asked again.
fn next(batch: Batch) -> (Batch, Output) {
    if batch.size == 0 || batch.size > MAX_CALLS || batch.released > batch.size {
        return (batch, Output::Reject);
    }
    if batch.released == batch.size {
        return (empty(), Output::Request);
    }
    let slot = batch.slots[batch.released];
    match slot {
        Slot::Answered(answered) => {
            let moved = Batch {
                released: batch.released + 1,
                ..batch
            };
            (moved, Output::Release(answered))
        }
        Slot::Open | Slot::Live(_) => (batch, Output::Wait),
    }
}

/// The operator's interrupt closes every open call of a step in progress.
fn interrupt(batch: Batch) -> (Batch, Output) {
    if batch.size == 0 {
        (batch, Output::Reject)
    } else {
        (empty(), Output::End(Ended::Interrupted))
    }
}

/// The transition. `limit` bounds how many calls one model step may ask for.
pub fn step(batch: Batch, input: Input, limit: usize) -> (Batch, Output) {
    match input {
        Input::Open(n) => open(batch, n, limit),
        Input::Call(pos, inner) => call(batch, pos, inner),
        Input::Next => next(batch),
        Input::Interrupt => interrupt(batch),
    }
}

/// Whether two calls in one batch are independent and may run together (#1748):
/// neither writes the whole box (a writing command runs alone in its tree),
/// neither writes what the other reads or writes, and neither writes what the
/// verdict on the other read.
pub fn apart(
    a_writes_box: bool,
    b_writes_box: bool,
    write_write: bool,
    write_read: bool,
    read_write: bool,
    a_writes_b_verdict: bool,
    b_writes_a_verdict: bool,
) -> bool {
    !a_writes_box
        && !b_writes_box
        && !write_write
        && !write_read
        && !read_write
        && !a_writes_b_verdict
        && !b_writes_a_verdict
}

#[cfg(test)]
mod tests;
