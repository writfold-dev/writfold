//! Attempts at a gate, counted outside the process (#456,
//! `proofs/Calculus/Attempt.lean`, `spec/HarnessGate.tla`). Core writes an
//! attempt line before it runs a gate, tagged with the call that asked for
//! it and naming the receipt it will file, and closes the line with the
//! filing. A session killed between the gate's receipt and its own record
//! of completion leaves a call the journal can only call uncertain.
//! Reconciling it never runs anything: it names the receipt of the one
//! attempt tagged with that call, when that receipt exists and every line
//! of the ledger could be read; otherwise the call stays uncertain. The
//! operator can close an attempt by hand, as the one filing found or as
//! failed.
//!
//! Laws (each a theorem in `Calculus.Attempt`, linked by `*_implements`):
//! - `found_exact`: a filing is named only for exactly one candidate
//!   (a receipt that exists among the attempts tagged with the call) and
//!   no rival (a ledger line that could not be read, which could be the
//!   call's own attempt); none, or several, name nothing.
//! - `reconcile_needs_one`: closing an attempt as a filing needs exactly one
//!   candidate and no rival; closing it as abandoned is never a filing.
//! - `continue_needs_all`: the session may go on only when no attempt is
//!   open and the ledger holds every gate call the journal says returned.
//! - `missing_is_a_gap_only_with_intent`: a missing ledger blocks exactly
//!   when the journal recorded a gate intent for the run.
//! - `open_blocks`: an open attempt (a torn line counts as open) blocks.

/// What the ledger says of the receipt of an uncertain gate call.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Named {
    /// Exactly one receipt among the call's attempts: its filing.
    One,
    /// None: the call may not have filed, and stays uncertain.
    Nothing,
    /// More than one, or a line that cannot be read: which is the call's
    /// cannot be told, and it stays uncertain.
    Several,
}

/// What the ledger says of one call. `candidates`: receipts that exist among
/// the attempts tagged with the call. `rivals`: ledger lines that could not
/// be read (a torn last line included), any of which could be the call's.
pub fn found(candidates: u64, rivals: u64) -> Named {
    if candidates == 0 {
        Named::Nothing
    } else if candidates == 1 && rivals == 0 {
        Named::One
    } else {
        Named::Several
    }
}

/// How the operator closes an attempt that did not reconcile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Settle {
    /// It filed the one receipt found.
    Reconcile,
    /// It is recorded as failed and the line closed.
    Abandon,
}

/// What closing an attempt came to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Closed {
    /// Closed as the one receipt it filed.
    Filed,
    /// Closed as failed: nothing was filed for it.
    Failed,
    /// Refused: reconcile needs exactly one candidate. Nothing changed.
    Refused,
}

/// Close an attempt by the operator's answer, given the candidates and
/// rivals `found` reads: a filing only where it names one.
pub fn close(settle: Settle, (candidates, rivals): (u64, u64)) -> Closed {
    match settle {
        Settle::Abandon => Closed::Failed,
        Settle::Reconcile => {
            if candidates == 1 && rivals == 0 {
                Closed::Filed
            } else {
                Closed::Refused
            }
        }
    }
}

/// Whether the session may continue. `open`: attempts of the run with no
/// filing and no closing, a torn last line included. `ledger`: whether the
/// ledger exists, and how many attempts it holds. `journal`: the gate
/// intents the journal records for the run, and the gate calls it says
/// returned.
pub fn may_continue(open: u64, ledger: (bool, u64), journal: (u64, u64)) -> bool {
    let (present, attempts) = ledger;
    let (intents, returned) = journal;
    if open > 0 {
        false
    } else if !present {
        intents == 0
    } else {
        attempts >= returned
    }
}

#[cfg(test)]
mod tests;
