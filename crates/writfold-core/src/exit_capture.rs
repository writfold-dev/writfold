//! Prospective capture of a mechanical loop exit (#429). The caller interns
//! validated keys, ordered scope patterns, paths and verified receipt digests
//! by exact identity within one call. IDs (including zero) are not persisted.
//! Parsing, hashing and reading declarations and clone configuration are IO
//! boundary obligations; an incomplete inventory must not be supplied.
use crate::gate::{Evidence, Outcome, Standing, State, current};

/// One row per declaration, not per remote. URL comparisons are exact.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Candidate {
    /// The selected subject's name is the canonical name or a declared alias.
    pub named: bool,
    /// Some remote is at the primary URL.
    pub primary: bool,
    /// Some remote is at a declared mirror.
    pub mirror: bool,
    /// Interned digest of the tagged canonical name and primary URL pair.
    pub key: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Subject {
    Repository,
    Record,
    Delivery,
}

/// Facts from the effective definition and the subject it judges.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Command {
    /// Class is exactly `mechanical`.
    pub mechanical: bool,
    pub subject: Subject,
    /// Number of `repo:` scope patterns.
    pub stores: usize,
    pub scope: usize,
}

/// Derive independently at command capture and at judgment. Exactly one
/// declaration may match by name OR remote, and it must match by both.
pub fn repository_key(command: &Command, candidates: &[Candidate]) -> Option<usize> {
    if !command.mechanical || !matches!(command.subject, Subject::Repository) || command.stores != 0
    {
        return None;
    }
    let mut found = None;
    let mut i = 0;
    while i < candidates.len() {
        let c = candidates[i];
        let remote = c.primary || c.mirror;
        if c.named || remote {
            if !c.named || !remote || matches!(found, Some(_)) {
                return None;
            }
            found = Some(c.key);
        }
        i += 1;
    }
    found
}

/// The one receipt selected by `gate::state`, paired at that index with
/// its premise- and time-aware evidence. Path and pin are from that read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Filing {
    pub mechanical: bool,
    pub subject: Subject,
    pub scope: usize,
    pub key: Option<usize>,
    pub evidence: Evidence,
    pub path: usize,
    pub pin: usize,
}

/// Which repository and exact filing the judgment can witness. The caller
/// retains the exit definition, scope and premise order from this judgment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Witness {
    pub key: usize,
    pub path: usize,
    pub pin: usize,
}

/// Never search for another receipt, even when the selected one is stale.
pub fn capture_exit(
    command: &Command,
    candidates: &[Candidate],
    standing: Standing,
    selected: Option<&Filing>,
) -> Option<Witness> {
    let Some(f) = selected else {
        return None;
    };
    let Some(key) = repository_key(command, candidates) else {
        return None;
    };
    let Some(recorded) = f.key else {
        return None;
    };
    if key != recorded || f.scope != command.scope {
        return None;
    }
    if !f.mechanical || !matches!(f.subject, Subject::Repository) || !current(&f.evidence) {
        return None;
    }
    match (standing, f.evidence.outcome) {
        (Standing::Checked(State::Satisfied), Outcome::Pass)
        | (Standing::Checked(State::Failed), Outcome::Fail)
        | (Standing::Checked(State::Unknown), Outcome::Unknown) => Some(Witness {
            key,
            path: f.path,
            pin: f.pin,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
