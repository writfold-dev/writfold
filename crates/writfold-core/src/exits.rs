//! Two adjacent observations of one mechanical loop exit (#111). These are
//! the receipts cited when bodies began, not a history of invocations.
//! See RFC 2026-12-14-recorded-exits for the caller's binding obligations.
use crate::gate::Outcome;
use alloc::vec::Vec;

/// Equality in one dimension only. A change is not an improvement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Delta {
    Same,
    Changed,
    Unknown,
}

/// One validated `until` reference and facts from the receipt it resolves to.
/// Supply `None` instead for a missing, corrupt, ambiguous or unbound record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Observation {
    /// Body round that began on this observation, not the splice ordinal.
    pub round: u64,
    /// Canonical run, parent, pinned body closure, gate, repository and scope declaration.
    pub context: Vec<u8>,
    /// Canonical identity of the explicitly cited receipt within this run.
    pub receipt: Vec<u8>,
    /// Recorded scope content digest.
    pub subject: Vec<u8>,
    /// Ordered premise IDs and revisions. A known empty list has a nonempty encoding.
    pub inputs: Vec<u8>,
    /// Definition digest, including declared checker files and directory members.
    pub definition: Vec<u8>,
    pub outcome: Outcome,
}

/// Two references to one receipt are not two independent results.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Comparison {
    pub reused: bool,
    pub subject: Delta,
    pub inputs: Delta,
    pub definition: Delta,
    pub outcome: Delta,
}

/// Empty bytes on either side mean the dimension is unknown.
pub fn delta(prior: &[u8], current: &[u8]) -> Delta {
    if prior.is_empty() || current.is_empty() {
        Delta::Unknown
    } else if crate::bytes::same(prior, current) {
        Delta::Same
    } else {
        Delta::Changed
    }
}

/// Compare pass/fail only under one known checker definition.
pub fn outcome_delta(definition: Delta, prior: Outcome, current: Outcome) -> Delta {
    match (definition, prior, current) {
        (Delta::Same, Outcome::Pass, Outcome::Pass)
        | (Delta::Same, Outcome::Fail, Outcome::Fail) => Delta::Same,
        (Delta::Same, Outcome::Pass, Outcome::Fail)
        | (Delta::Same, Outcome::Fail, Outcome::Pass) => Delta::Changed,
        _ => Delta::Unknown,
    }
}

/// `None` means the pair cannot be established. The first body had no
/// `until`; never bridge a missing round or manufacture a terminal one.
pub fn compare(prior: Option<&Observation>, current: Option<&Observation>) -> Option<Comparison> {
    let (Some(p), Some(c)) = (prior, current) else {
        return None;
    };
    if c.round <= 2 || p.round != c.round - 1 {
        return None;
    }
    if !matches!(delta(&p.context, &c.context), Delta::Same) {
        return None;
    }
    let reused = match delta(&p.receipt, &c.receipt) {
        Delta::Same => true,
        Delta::Changed => false,
        Delta::Unknown => return None,
    };
    let definition = delta(&p.definition, &c.definition);
    Some(Comparison {
        reused,
        subject: delta(&p.subject, &c.subject),
        inputs: delta(&p.inputs, &c.inputs),
        definition,
        outcome: outcome_delta(definition, p.outcome, c.outcome),
    })
}

#[cfg(test)]
mod tests;
