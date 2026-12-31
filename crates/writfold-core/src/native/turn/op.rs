//! First-order operation descriptor and pre-performer admission decision
//! (#1744, `docs/rfcs/2026-12-26-harness-calculus.md`, `proofs/Calculus/Turn.lean`).
//!
//! A tool is a pure function returning one operation at a time; performers
//! execute IO and decide nothing about who may act. Before any performer runs
//! IO, [`judge_op`] checks the tool's declared bound, the agent's scope, the
//! judge's verdict, and the verdict stamp's freshness.
//!
//! Laws (proved in `Calculus.Turn`, linked in `Writfold.Core.Conform.Turn`):
//! - `step_sound`: `Perform(k)` is returned only when the operation is within
//!   its bound, inside the agent's scope, passed by the judge, and its stamp
//!   still stands.
//! - `nothing_beyond_scope`: an operation outside the agent's scope never
//!   reaches `Perform`.
//! - `out_of_bound_faults`: a tool asking outside its bound faults and performs
//!   nothing.
//! - `stale_stamp_rejudges`: a passed operation whose verdict stamp moved is
//!   sent back for re-judgement, never performed.

/// The four first-order operations a pure tool function may request (#1744).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpKind {
    /// Read a cell or view without mutating the store.
    Look,
    /// Compare-and-swap change over declared cells.
    Change,
    /// Start a child turn, task, or command.
    Start,
    /// Emit a message, ask, or route payload.
    Tell,
}

/// What the driver hands to [`judge_op`] before invoking any performer (#1744).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OpRequest {
    pub kind: OpKind,
    pub in_scope: bool,
    pub within_bound: bool,
    pub verdict_passed: bool,
    pub stamp_fresh: bool,
}

/// Decision produced before any performer executes IO (#1744).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpStep {
    /// Hand this exact operation to its performer.
    Perform(OpKind),
    /// Refuse the operation without performing IO.
    Refuse,
    /// Re-judge the operation because a cell the verdict read moved.
    Rejudge,
    /// The tool requested an operation outside its declared bound; fault.
    FaultOutOfBound,
}

/// Judge one tool operation before any performer runs IO (#1744).
pub fn judge_op(req: OpRequest) -> OpStep {
    if !req.within_bound {
        OpStep::FaultOutOfBound
    } else if !req.in_scope || !req.verdict_passed {
        OpStep::Refuse
    } else if !req.stamp_fresh {
        OpStep::Rejudge
    } else {
        OpStep::Perform(req.kind)
    }
}

#[cfg(test)]
mod tests;
