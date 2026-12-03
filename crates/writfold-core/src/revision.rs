//! Record revisions and replacement (#256, RFC
//! 2026-12-03-record-revisions): a citation of a KB record may pin the
//! revision it read (the Git blob of the record's file, the premise pin of
//! #257), and a replaced record names its successor.
//!
//! - [`cited`]: the verdict of a pinned record citation. The state is
//!   compared as before; at the cited state the pin decides, and a present
//!   revision that cannot be read is no verdict (law A).
//! - [`current`]: whether a reading still holds of the present, from that
//!   verdict alone; the record's state is never an input (law T).
//! - [`old`]: where the cited revision's text is read from: the present
//!   file, a commit of this clone, or nowhere here. The successor is never
//!   offered (law R).
//! - [`hop`], [`successor`]: one link of a replacement chain, and whether
//!   the chain tells a current successor: only when every link resolved to
//!   one record (law U, through [`crate::account::whole`]).
//!
//! Reading the index, hashing files and walking the chain are the caller's
//! (tested). In the Charon `start_from` list; `proofs/Writfold/Revision.lean`
//! proves every function for every input.

use crate::account::{Member, whole};
use crate::guard::Fact;
use crate::pin::Pin;
use crate::verdict::{Observed, Verdict, observed};

/// The verdict of a record citation that pins a revision. `state` is the
/// fact a state comparison observes (`None` when the record is gone,
/// `Some(None)` when it has no status, else whether the cited state is the
/// present one); `pinned` is [`crate::pin::revision`] of the cited blob
/// against the record's present one. Away from the cited state the answer
/// is today's; at it, a held pin is fresh, a moved one changed, and one
/// that cannot be read is unverifiable, never fresh and never changed.
pub fn cited(state: Option<Option<bool>>, pinned: Pin) -> Verdict {
    match state {
        Some(Some(true)) => match pinned {
            Pin::Held => Verdict::Fresh,
            Pin::Moved => Verdict::Changed,
            Pin::Aged | Pin::Unreadable => Verdict::Unverifiable,
        },
        _ => observed(Observed::State(state)),
    }
}

/// Whether a reading still holds of the present: met when fresh, unmet when
/// the verdict says the cited text changed, moved, went or aged, unknown
/// when it could not be told (and for an authored mark or a due recheck,
/// which say nothing of the present).
pub fn current(said: Verdict) -> Fact {
    match said {
        Verdict::Fresh => Fact::Met,
        Verdict::Changed | Verdict::Gone | Verdict::Moved | Verdict::Renamed | Verdict::Expired => {
            Fact::Unmet
        }
        Verdict::Unverifiable | Verdict::Marked | Verdict::Due => Fact::Unknown,
    }
}

/// Where the cited revision's text is read from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Old {
    /// The record's file holds it now.
    Here,
    /// A commit of this clone holds it at the record's path.
    Earlier,
    /// Not in this clone: unresolved.
    Unresolved,
}

/// The route to a cited revision: the present file when the pin holds,
/// else a commit of this clone that holds it (`in_clone`), else none. The
/// successor's text is never offered in its place.
pub fn old(pinned: Pin, in_clone: bool) -> Old {
    match pinned {
        Pin::Held => Old::Here,
        Pin::Moved | Pin::Aged | Pin::Unreadable => {
            if in_clone {
                Old::Earlier
            } else {
                Old::Unresolved
            }
        }
    }
}

/// How one link of a replacement chain resolved.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Hop {
    /// It names one record and exactly one record answers it.
    One,
    /// It names no record, or one that no record answers: a gap.
    Missing,
    /// It names two or more, or two or more records answer it.
    Branch,
    /// It names a record already on the chain: a cycle.
    Revisit,
    /// The walk stopped at its bound before the chain ended.
    Cut,
}

/// A link as a member of the chain's universe: judged when it resolved to
/// one record, else left over.
pub fn hop(link: Hop) -> Member {
    match link {
        Hop::One => Member::Judged,
        Hop::Missing | Hop::Branch | Hop::Revisit | Hop::Cut => Member::Remainder,
    }
}

/// What a replacement chain says of its record's current successor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Successor {
    /// No link: the record is not replaced.
    Itself,
    /// Every link resolved: the chain's last record.
    Told,
    /// A link did not resolve: no current successor can be told.
    Unknown,
}

/// The chain's answer over its links, each as [`hop`] made it: none is
/// the record itself; a whole chain tells its last record; otherwise
/// unknown, whatever the links before the gap resolved to.
pub fn successor(links: &[Member]) -> Successor {
    if links.is_empty() {
        Successor::Itself
    } else if whole(links) {
        Successor::Told
    } else {
        Successor::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    const PINS: [Pin; 4] = [Pin::Held, Pin::Moved, Pin::Aged, Pin::Unreadable];
    const HOPS: [Hop; 5] = [Hop::One, Hop::Missing, Hop::Branch, Hop::Revisit, Hop::Cut];

    #[test]
    fn a_pin_decides_only_at_the_cited_state() {
        let states = [None, Some(None), Some(Some(false)), Some(Some(true))];
        for state in states {
            for pin in PINS {
                let v = cited(state, pin);
                if state == Some(Some(true)) {
                    let want = match pin {
                        Pin::Held => Verdict::Fresh,
                        Pin::Moved => Verdict::Changed,
                        Pin::Aged | Pin::Unreadable => Verdict::Unverifiable,
                    };
                    assert_eq!(v, want);
                } else {
                    assert_eq!(v, observed(Observed::State(state)));
                }
                if pin == Pin::Held {
                    assert_eq!(v, observed(Observed::State(state)));
                }
            }
        }
    }

    #[test]
    fn currency_is_the_verdict_alone() {
        assert_eq!(current(Verdict::Fresh), Fact::Met);
        assert_eq!(current(Verdict::Changed), Fact::Unmet);
        assert_eq!(current(Verdict::Gone), Fact::Unmet);
        assert_eq!(current(Verdict::Unverifiable), Fact::Unknown);
        assert_eq!(current(Verdict::Due), Fact::Unknown);
        assert_eq!(current(Verdict::Marked), Fact::Unknown);
    }

    #[test]
    fn an_old_revision_not_here_is_unresolved() {
        for c in [false, true] {
            assert_eq!(old(Pin::Held, c), Old::Here);
        }
        for pin in [Pin::Moved, Pin::Aged, Pin::Unreadable] {
            assert_eq!(old(pin, true), Old::Earlier);
            assert_eq!(old(pin, false), Old::Unresolved);
        }
    }

    #[test]
    fn a_chain_with_a_gap_tells_no_successor() {
        assert_eq!(successor(&[]), Successor::Itself);
        let ones: Vec<Member> = [Hop::One, Hop::One].iter().map(|h| hop(*h)).collect();
        assert_eq!(successor(&ones), Successor::Told);
        for bad in HOPS.into_iter().filter(|h| *h != Hop::One) {
            for at in 0..3 {
                let mut links: Vec<Member> = [Hop::One; 3].iter().map(|h| hop(*h)).collect();
                links[at] = hop(bad);
                assert_eq!(successor(&links), Successor::Unknown, "{bad:?} at {at}");
            }
        }
    }
}
