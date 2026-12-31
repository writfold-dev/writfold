//! Verdict stamp re-check before a performer starts (#1741,
//! `docs/rfcs/2026-12-26-harness-calculus.md`, `proofs/Calculus/Verdict.lean`).
//!
//! A verdict names the cells it read at judgement time. The performer starts
//! only while every cell the verdict read still holds the identity it had at
//! judgement; otherwise the call is judged again, never started on a stale
//! pass. A person's approval is void only when what they were shown moved or
//! they took it back before the start.
//!
//! Laws (proved in `Calculus.Verdict`, linked in `Writfold.Core.Conform.Verdict`):
//! - `cell_unchanged_iff`: one read cell is unchanged iff its identity at
//!   start equals its identity at judgement.
//! - `all_unchanged_iff`: a verdict's stamp holds iff every read cell is
//!   unchanged.
//! - `start_only_while_unchanged`: `recheck` and `check_stamps` return `Start`
//!   only when no cell the verdict read has moved.
//! - `changed_triggers_rejudge`: any moved read cell triggers `Rejudge`.
//! - `approval_holds_iff`, `revoked_voids_approval`, `moved_shown_voids_approval`:
//!   an operator's yes holds iff neither revoked nor invalidated by movement
//!   of what was shown.

/// What the engine must do at a performer's start after comparing what the
/// verdict read (#1741).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VerdictAction {
    /// Every cell the verdict read is as it was: the performer may start.
    Start,
    /// At least one cell the verdict read has moved: judge the call again.
    Rejudge,
}

/// One cell identity recorded when the verdict was made and compared at start.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReadStamp {
    pub at_judgement: u64,
    pub at_start: u64,
}

/// Whether one cell the verdict read still holds the digest/generation it had
/// at judgement time (#1741).
pub fn cell_unchanged(at_judgement: u64, at_start: u64) -> bool {
    at_judgement == at_start
}

/// Whether every cell the verdict read is unchanged at start (#1741).
pub fn all_unchanged(stamps: &[ReadStamp]) -> bool {
    let mut i = 0;
    while i < stamps.len() {
        if !cell_unchanged(stamps[i].at_judgement, stamps[i].at_start) {
            return false;
        }
        i += 1;
    }
    true
}

/// Decide whether the performer may start or the call must be judged again
/// given whether any read cell changed (#1741).
pub fn recheck(changed_read_cells: bool) -> VerdictAction {
    if changed_read_cells {
        VerdictAction::Rejudge
    } else {
        VerdictAction::Start
    }
}

/// Compare all cells a verdict read and return `Start` only while every one
/// is unchanged, else `Rejudge` (#1741).
pub fn check_stamps(stamps: &[ReadStamp]) -> VerdictAction {
    recheck(!all_unchanged(stamps))
}

/// Whether a person's prior approval still holds at start: void only when
/// what they were shown moved or they revoked it (#1741).
pub fn approval_holds(shown_changed: bool, revoked: bool) -> bool {
    !shown_changed && !revoked
}

#[cfg(test)]
mod tests;
