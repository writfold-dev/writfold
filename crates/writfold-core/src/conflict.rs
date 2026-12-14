//! Declared decision disputes (#139). The caller binds each incident
//! `disputes` relationship to its source and two distinct IDs at one
//! snapshot. No rank, citation verdict or other body's visibility is evidence.
use crate::account::search;
use crate::decision::State::{self, Deferred, Draft, Proposed, Regressed, Rejected, Superseded};
use crate::guard::Fact;

/// The live answer set of `why`. Use `Other` for an unresolved endpoint,
/// including a broken replacement chain; never substitute a successor.
pub fn live(state: State) -> Fact {
    match state {
        State::Accepted | State::Applied | State::Verified | State::Landing => Fact::Met,
        State::Other => Fact::Unknown,
        Deferred | Draft | Proposed | Regressed | Rejected | Superseded => Fact::Unmet,
    }
}

/// Equality of target sources and of their qualifier tuples. An absent
/// subject, mismatched field presence or malformed comparison supplies None.
/// Uninterpreted relationship conditions do not establish applicability.
pub fn scope(subject: Option<bool>, qualifiers: Option<bool>, unconditional: bool) -> Fact {
    match (subject, qualifiers, unconditional) {
        (Some(true), Some(true), true) => Fact::Met,
        (Some(_), Some(_), true) => Fact::Unmet,
        _ => Fact::Unknown,
    }
}

/// From the relationship's written status, never the parser's default.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisputeOrigin {
    /// Explicit or confirmed.
    Authored,
    Inferred,
    Retired,
    /// Disputed, absent or unrecognised.
    Unknown,
}

/// Keep the original source and status alongside this result for display.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Finding {
    Declared,
    Inferred,
    Unknown,
    Out,
}

/// Whether one incident relationship declares an applicable dispute. A
/// missing end cannot be masked by an apparent scope mismatch or vice versa.
pub fn resolve(
    origin: DisputeOrigin,
    sourced: bool,
    left: Fact,
    right: Fact,
    scope: Fact,
) -> Finding {
    if !sourced {
        return Finding::Unknown;
    }
    match origin {
        DisputeOrigin::Unknown => Finding::Unknown,
        DisputeOrigin::Retired => Finding::Out,
        DisputeOrigin::Authored | DisputeOrigin::Inferred => match (left, right, scope) {
            (Fact::Unknown, _, _) | (_, Fact::Unknown, _) | (_, _, Fact::Unknown) => {
                Finding::Unknown
            }
            (Fact::Met, Fact::Met, Fact::Met) => {
                if matches!(origin, DisputeOrigin::Authored) {
                    Finding::Declared
                } else {
                    Finding::Inferred
                }
            }
            _ => Finding::Out,
        },
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Notice {
    pub finding: Finding,
    /// Its warning was included, not merely the other endpoint's body.
    pub shown: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Report {
    /// A witness survives both an incomplete scan and incomplete delivery.
    pub found: Fact,
    pub partial: bool,
}

/// Account for *all* examined relationships, including omitted warnings.
/// `cut` means the supplied slice may not cover the universe.
pub fn report(notices: &[Notice], cut: bool) -> Report {
    let mut witness = false;
    let mut gap = cut;
    let mut hidden = false;
    let mut i = 0;
    while i < notices.len() {
        let notice = notices[i];
        match notice.finding {
            Finding::Declared => witness = true,
            Finding::Unknown => gap = true,
            Finding::Inferred | Finding::Out => {}
        }
        if !notice.shown && !matches!(notice.finding, Finding::Out) {
            hidden = true;
        }
        i += 1;
    }
    Report {
        found: search(!gap, witness),
        partial: gap || hidden,
    }
}

#[cfg(test)]
mod tests;
