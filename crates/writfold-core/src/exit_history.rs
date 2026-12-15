//! Fold facts for a named pair of recorded loop exits (#429, #111).
//! Expansion and counting are the same tested boundary as `plan again`.
use crate::exits::{Comparison, Delta};

/// Check *every* sibling against its one-based expansion position. Only
/// the body count through this slot supplies the requested round number.
pub fn slot(ordinal: u64, position: u64, body: bool, rank: u64, wanted: u64) -> Option<bool> {
    if ordinal == 0 || ordinal != position {
        return None;
    }
    Some(body && rank == wanted)
}

/// Counts over the complete fold, not just events matching a gate.
#[derive(Clone, Copy, Debug, Default)]
pub struct History {
    pub invalid: usize,
    pub disorder: usize,
    pub conflicting_closes: usize,
    pub bad_slots: usize,
    pub loops: usize,
    pub gates: usize,
    pub bodies: usize,
    pub maximum: usize,
    pub again: bool,
}

/// Only an intended repeat of an unambiguous loop can supply an exit.
/// This does not authorize another round, even when the loop is spent.
pub fn history(h: &History) -> bool {
    h.invalid == 0
        && h.disorder == 0
        && h.conflicting_closes == 0
        && h.bad_slots == 0
        && h.loops == 1
        && h.gates == 1
        && h.bodies <= h.maximum
        && h.again
}

/// Changes and receipt reuse are informative. Only missing facts make
/// the historical comparison incomplete.
pub fn partial(pair: Option<&Comparison>) -> bool {
    let Some(c) = pair else { return true };
    matches!(c.subject, Delta::Unknown)
        || matches!(c.inputs, Delta::Unknown)
        || matches!(c.definition, Delta::Unknown)
        || matches!(c.outcome, Delta::Unknown)
}

#[cfg(test)]
mod tests;
