//! Bind one requested loop boundary to its own receipt (#429). All keys are
//! interned without collisions in one read; zero and empty identity bytes
//! denote missing or malformed values. Parsing, hashing and canonical encoding
//! are caller obligations (RFC 2026-12-14-recorded-exits).
use crate::exits::{Delta, Observation, delta};
use crate::gate::{Outcome, Standing, State};
use alloc::vec::Vec;

/// The requested boundary in a complete history, or the boundary actually read.
#[derive(Clone, Debug)]
pub struct ExpectedExit {
    pub run: u64,
    /// Full loop parent path.
    pub parent: u64,
    pub round: u64,
    pub gate: u64,
    /// Pinned body and its exact transitive include map.
    pub closure: u64,
    /// Canonical (run, parent, closure, gate, repository, scope), not the round.
    pub context: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct ReferencePin {
    /// Canonical (run, KB-relative receipt path), not a digest.
    pub reference: Vec<u8>,
    /// Interned verified receipt digest, never a truncated hash.
    pub digest: u64,
}

/// The splice witness. Count occurrences before discarding any invalid ones.
#[derive(Clone, Debug)]
pub struct ExitEvent {
    pub event_count: u64,
    pub until_count: u64,
    pub intact: bool,
    pub boundary: ExpectedExit,
    pub mechanical: bool,
    pub standing: Standing,
    pub pin: ReferencePin,
    /// Declared name and digest of primary URL.
    pub repository: u64,
    /// Ordered scope patterns.
    pub scope: u64,
    pub definition: Vec<u8>,
}

/// Candidate at the cited path in the same immutable tree, never a fallback.
#[derive(Clone, Debug)]
pub struct ExitReceipt {
    pub candidate_count: u64,
    pub outcome: Outcome,
    pub intact: bool,
    pub retained_intact: bool,
    pub run: u64,
    pub gate: u64,
    pub mechanical: bool,
    pub record_subject: bool,
    pub cross_repo_scope: bool,
    pub pin: ReferencePin,
    pub repository: u64,
    pub scope: u64,
    pub definition: Vec<u8>,
    /// Recorded scope content digest.
    pub subject: Vec<u8>,
    /// Join of this event's premise order and this receipt's revisions:
    /// None invalid, zero bytes missing order, encoded [] known zero.
    pub inputs: Option<Vec<u8>>,
}

/// Supply `None` for incomplete history. Supply the other requested splice's
/// pin even when its receipt is unreadable: a conflict disqualifies both.
pub fn bind_exit(
    expected: Option<ExpectedExit>,
    event: ExitEvent,
    receipt: ExitReceipt,
    other_pin: Option<ReferencePin>,
) -> Option<Observation> {
    let Some(want) = expected else { return None };
    let Some(inputs) = receipt.inputs else {
        return None;
    };
    let at = event.boundary;
    let pin = event.pin;
    let unique = event.event_count == 1 && event.until_count == 1 && receipt.candidate_count == 1;
    let intact = event.intact && receipt.intact && receipt.retained_intact;
    let run = want.run != 0 && at.run == want.run && receipt.run == want.run;
    let position =
        want.parent != 0 && at.parent == want.parent && want.round >= 2 && at.round == want.round;
    let same_gate = want.gate != 0 && at.gate == want.gate && receipt.gate == want.gate;
    let body = want.closure != 0 && at.closure == want.closure;
    let command = event.mechanical
        && receipt.mechanical
        && !receipt.record_subject
        && !receipt.cross_repo_scope;
    let checked = matches!(
        (event.standing, receipt.outcome),
        (Standing::Checked(State::Satisfied), Outcome::Pass)
            | (Standing::Checked(State::Failed), Outcome::Fail)
            | (Standing::Checked(State::Unknown), Outcome::Unknown)
    );
    let repository = event.repository != 0 && event.repository == receipt.repository;
    let scope = event.scope != 0 && event.scope == receipt.scope;
    let pinned = pin.digest != 0 && pin.digest == receipt.pin.digest;
    if !unique || !intact || !run || !position || !same_gate || !body || !command || !checked {
        return None;
    }
    if !repository || !scope || !pinned || receipt.subject.is_empty() {
        return None;
    }
    if !matches!(delta(&want.context, &at.context), Delta::Same) {
        return None;
    }
    if !matches!(delta(&event.definition, &receipt.definition), Delta::Same) {
        return None;
    }
    if !matches!(delta(&pin.reference, &receipt.pin.reference), Delta::Same) {
        return None;
    }
    if let Some(other) = other_pin
        && pin.digest != other.digest
        && matches!(delta(&pin.reference, &other.reference), Delta::Same)
    {
        return None;
    }
    Some(Observation {
        round: at.round,
        context: at.context,
        receipt: pin.reference,
        subject: receipt.subject,
        inputs,
        definition: receipt.definition,
        outcome: receipt.outcome,
    })
}

#[cfg(test)]
mod tests;
