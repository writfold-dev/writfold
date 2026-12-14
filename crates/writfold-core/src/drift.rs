//! Independent readings of a decision's acceptance pin and current citations
//! (#422). The caller validates the snapshot and the material encoding and
//! supplies one effective verdict or absence per examined occurrence.
use crate::guard::Fact;
use crate::pin::{Pin, revision};
use crate::revision::current;
use crate::verdict::Verdict;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Workflow {
    /// Missing version or workflow 2.
    Earlier,
    V3,
    /// Unsupported workflow or unresolved read.
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Binding {
    pub matches: Fact,
    pub partial: bool,
}

/// Only an absent field on an earlier record is an expected absence.
/// Supply `Some(&[])` for a present but invalid field, never `None`.
pub fn binding(workflow: Workflow, recorded: Option<&[u8]>, present: Option<&[u8]>) -> Binding {
    let matches = match (workflow, recorded, present) {
        (Workflow::V3, Some(old), Some(now)) if !now.is_empty() => match revision(old, Some(now)) {
            Pin::Held => Fact::Met,
            Pin::Moved => Fact::Unmet,
            Pin::Aged | Pin::Unreadable => Fact::Unknown,
        },
        _ => Fact::Unknown,
    };
    let legacy = matches!((workflow, recorded), (Workflow::Earlier, None));
    Binding {
        matches,
        partial: !legacy && matches!(matches, Fact::Unknown),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Evidence {
    pub current: Fact,
    pub empty: bool,
    pub partial: bool,
    pub fresh: usize,
    pub stale: usize,
    pub unknown: usize,
    pub unchecked: usize,
    pub omitted: usize,
}

/// A negative witness survives any gap. `cut` means more occurrences may
/// exist. `details` counts selected occurrences, not lines or page rows.
pub fn evidence(seen: &[Option<Verdict>], cut: bool, details: usize) -> Evidence {
    let mut fresh = 0;
    let mut stale = 0;
    let mut unknown = 0;
    let mut unchecked = 0;
    let mut i = 0;
    while i < seen.len() {
        let entry = seen[i];
        match entry {
            None => unchecked += 1,
            Some(v) => match current(v) {
                Fact::Met => fresh += 1,
                Fact::Unmet => stale += 1,
                Fact::Unknown => unknown += 1,
            },
        }
        i += 1;
    }
    let partial = unknown > 0 || unchecked > 0 || cut;
    let current = if stale > 0 {
        Fact::Unmet
    } else if !partial && fresh > 0 {
        Fact::Met
    } else {
        Fact::Unknown
    };
    Evidence {
        current,
        empty: !cut && seen.is_empty(),
        partial,
        fresh,
        stale,
        unknown,
        unchecked,
        omitted: seen.len().saturating_sub(details),
    }
}

#[cfg(test)]
mod tests;
