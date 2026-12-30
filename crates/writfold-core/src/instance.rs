//! One subject's facts over one relation, interpreted once for every
//! reader (#357, RFC 2026-12-03-shared-record-semantics, slice 2): whether
//! a link is from the subject ([`from_is`], `Calculus.Instance.KB.fromIs`),
//! the subject's live ends and whether they are all of them ([`ends_of`],
//! `Calculus.Instance.endsOf`), `out:R` ([`out_atom`],
//! `Calculus.Instance.outAtom … none`) and the counted place
//! ([`count_place`], `Calculus.counted`), the last two derived from the one
//! value [`interpret`] computes. `kb vocab check` and `find --where` read
//! that value, so they are never handed different ends.
//!
//! Positions index the snapshot's nodes (its assets, then any other end the
//! index resolved a link to); no text crosses the boundary. Filling the
//! links from the index and the vocabulary is the tested reader in
//! `writfold-kb` (`vocab/snapshot.rs`). Translated and proved:
//! `proofs/Writfold/Instance.lean` (specs), `proofs/Writfold/Conform/Interpret.lean`
//! (links to the calculus).

use crate::account::search;
use crate::guard::Fact;
use crate::vocab::{Ask, Fit, counted, live, placed};
use alloc::vec::Vec;

/// A link's written end, resolved once for every reader (law R,
/// `Calculus.Instance.KB.endOf`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Endpoint {
    /// The node at this position: by its ID, or as the only one the text is
    /// another name of.
    One(usize),
    /// Another name of two or more assets: their positions are the `len`
    /// entries of `maybe` from `at`. Never a choice.
    Ambiguous { at: usize, len: usize },
    /// Nothing here answers to it.
    Missing,
}

/// One relationship record, as positions and flags.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Link {
    /// The relation, as a position among the relations read.
    pub rel: usize,
    pub from: Endpoint,
    /// The target the index resolved the link to.
    pub to: Endpoint,
    /// Its status is a built-in closed word.
    pub closed: bool,
    /// Its status is a final state of its relation's lifecycle.
    pub last: bool,
}

/// What was read: the family's universe is whole (law U, every member
/// judged), and the relation's lifecycle was told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Told {
    pub whole: bool,
    pub lifecycle: bool,
}

/// A subject's ends over one relation: the targets of its live links, in
/// link order with repeats kept, and whether they are all of them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ends {
    pub ends: Vec<usize>,
    pub whole: bool,
}

/// What every reader takes of one subject and one relation.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Interpreted {
    pub ends: Ends,
    /// `out:R` of the subject.
    pub out: Fact,
    /// The counted place, or `Free` when the relation asks nothing of it.
    pub count: Fit,
}

/// Whether the subject may be among the `len` positions of `maybe` from
/// `at`: it is one of them, or one of them lies outside `maybe`.
fn among(maybe: &[usize], at: usize, len: usize, subject: usize) -> bool {
    let mut p = at;
    let mut left = len;
    while left > 0 {
        if let Some(x) = maybe.get(p) {
            if *x == subject {
                return true;
            }
        } else {
            return true;
        }
        p += 1;
        left -= 1;
    }
    false
}

/// Whether a link written from `end` is from `subject` (`KB.fromIs`): met
/// when it names the subject; unknown when it is ambiguous and may be it;
/// unmet otherwise. An ambiguity is never a match.
pub fn from_is(end: &Endpoint, maybe: &[usize], subject: usize) -> Fact {
    match end {
        Endpoint::One(at) => {
            if *at == subject {
                Fact::Met
            } else {
                Fact::Unmet
            }
        }
        Endpoint::Ambiguous { at, len } => {
            if among(maybe, *at, *len, subject) {
                Fact::Unknown
            } else {
                Fact::Unmet
            }
        }
        Endpoint::Missing => Fact::Unmet,
    }
}

/// The ends of `subject` over the relation `rel` (`Calculus.Instance.endsOf`):
/// the targets of its live links whose `from` is the subject, and whole
/// when the universe is, every such link's liveness was told, every live
/// one resolved, and no link that may be from the subject (an ambiguous
/// `from`) is live or untold.
pub fn ends_of(links: &[Link], maybe: &[usize], subject: usize, rel: usize, told: Told) -> Ends {
    let mut ends: Vec<usize> = Vec::new();
    let mut whole = told.whole;
    let mut i = 0;
    while i < links.len() {
        let link = links[i];
        if link.rel == rel {
            let alive = live(link.closed, told.lifecycle, link.last);
            match from_is(&link.from, maybe, subject) {
                Fact::Met => match alive {
                    Fact::Met => match link.to {
                        Endpoint::One(to) => ends.push(to),
                        Endpoint::Ambiguous { .. } | Endpoint::Missing => whole = false,
                    },
                    Fact::Unknown => whole = false,
                    Fact::Unmet => {}
                },
                Fact::Unknown => match alive {
                    Fact::Unmet => {}
                    Fact::Met | Fact::Unknown => whole = false,
                },
                Fact::Unmet => {}
            }
        }
        i += 1;
    }
    Ends { ends, whole }
}

/// `out:R` over the ends (`Calculus.Instance.out_is_count`): an end is a
/// witness; "none" needs them whole.
pub fn out_atom(ends: &Ends) -> Fact {
    search(ends.whole, !ends.ends.is_empty())
}

/// The counted place a relation asking `ask` adds (`Calculus.counted`,
/// placed by law V).
pub fn count_place(ask: Ask, ends: &Ends) -> Fit {
    placed(Fact::Met, counted(ask, ends.whole, &ends.ends))
}

/// The ends once, and `out:R` and the counted place both from them.
pub fn interpret(
    links: &[Link],
    maybe: &[usize],
    subject: usize,
    rel: usize,
    ask: Option<Ask>,
    told: Told,
) -> Interpreted {
    let ends = ends_of(links, maybe, subject, rel, told);
    let out = out_atom(&ends);
    let count = match ask {
        Some(k) => count_place(k, &ends),
        None => Fit::Free,
    };
    Interpreted { ends, out, count }
}

/// The incoming ends of `subject` over relation `rel` (`Calculus.Instance.endsTo`, #1756):
/// the live resolved `from` ends of links whose `to` is `subject`, and whole when
/// the universe is, every such link's liveness was told, every live one resolved,
/// and no link whose `to` may be `subject` is live or untold.
pub fn ends_to(links: &[Link], maybe: &[usize], subject: usize, rel: usize, told: Told) -> Ends {
    let mut ends: Vec<usize> = Vec::new();
    let mut whole = told.whole;
    let mut i = 0;
    while i < links.len() {
        let link = links[i];
        if link.rel == rel {
            let alive = live(link.closed, told.lifecycle, link.last);
            match from_is(&link.to, maybe, subject) {
                Fact::Met => match alive {
                    Fact::Met => match link.from {
                        Endpoint::One(from) => ends.push(from),
                        Endpoint::Ambiguous { .. } | Endpoint::Missing => whole = false,
                    },
                    Fact::Unknown => whole = false,
                    Fact::Unmet => {}
                },
                Fact::Unknown => match alive {
                    Fact::Unmet => {}
                    Fact::Met | Fact::Unknown => whole = false,
                },
                Fact::Unmet => {}
            }
        }
        i += 1;
    }
    Ends { ends, whole }
}

/// `each_to` interpreted once: incoming ends, `in:R`, and the `each_to` counted place (#1756).
pub fn interpret_to(
    links: &[Link],
    maybe: &[usize],
    subject: usize,
    rel: usize,
    ask: Option<Ask>,
    told: Told,
) -> Interpreted {
    let ends = ends_to(links, maybe, subject, rel, told);
    let out = out_atom(&ends);
    let count = match ask {
        Some(k) => count_place(k, &ends),
        None => Fit::Free,
    };
    Interpreted { ends, out, count }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    const WHOLE: Told = Told {
        whole: true,
        lifecycle: true,
    };

    fn link(from: Endpoint, to: Endpoint) -> Link {
        Link {
            rel: 0,
            from,
            to,
            closed: false,
            last: false,
        }
    }

    #[test]
    fn an_ambiguous_from_is_a_doubt_never_a_match() {
        let maybe = [3, 5];
        let two = Endpoint::Ambiguous { at: 0, len: 2 };
        assert_eq!(from_is(&two, &maybe, 3), Fact::Unknown);
        assert_eq!(from_is(&two, &maybe, 5), Fact::Unknown);
        assert_eq!(from_is(&two, &maybe, 4), Fact::Unmet);
        assert_eq!(from_is(&Endpoint::One(4), &maybe, 4), Fact::Met);
        assert_eq!(from_is(&Endpoint::One(4), &maybe, 3), Fact::Unmet);
        assert_eq!(from_is(&Endpoint::Missing, &maybe, 3), Fact::Unmet);
        let outside = Endpoint::Ambiguous { at: 1, len: 2 };
        assert_eq!(from_is(&outside, &maybe, 9), Fact::Unknown);
    }

    #[test]
    fn the_ends_are_the_live_resolved_targets() {
        let mut closed = link(Endpoint::One(0), Endpoint::One(7));
        closed.closed = true;
        let links = [
            link(Endpoint::One(0), Endpoint::One(1)),
            closed,
            link(Endpoint::One(2), Endpoint::One(3)),
            link(Endpoint::One(0), Endpoint::One(1)),
            Link {
                rel: 1,
                ..link(Endpoint::One(0), Endpoint::One(4))
            },
        ];
        let got = interpret(&links, &[], 0, 0, Some(Ask::One), WHOLE);
        assert_eq!(got.ends.ends, vec![1, 1]);
        assert!(got.ends.whole);
        assert_eq!(got.out, Fact::Met);
        assert_eq!(got.count, Fit::Fits);
        let none = interpret(&links, &[], 9, 0, Some(Ask::Some), WHOLE);
        assert_eq!((none.out, none.count), (Fact::Unmet, Fit::Misfit));
        assert_eq!(interpret(&links, &[], 9, 0, None, WHOLE).count, Fit::Free);
    }

    #[test]
    fn what_was_not_read_withholds_none() {
        let partial = Told {
            whole: false,
            lifecycle: true,
        };
        let got = interpret(&[], &[], 0, 0, Some(Ask::Some), partial);
        assert_eq!((got.out, got.count), (Fact::Unknown, Fit::Untyped));
        let untold = Told {
            whole: true,
            lifecycle: false,
        };
        let one = [link(Endpoint::One(0), Endpoint::One(1))];
        assert!(!ends_of(&one, &[], 0, 0, untold).whole);
        let unresolved = [link(Endpoint::One(0), Endpoint::Missing)];
        assert!(!ends_of(&unresolved, &[], 0, 0, WHOLE).whole);
        let maybe = [0, 2];
        let doubt = [link(
            Endpoint::Ambiguous { at: 0, len: 2 },
            Endpoint::One(1),
        )];
        let got = interpret(&doubt, &maybe, 0, 0, Some(Ask::Some), WHOLE);
        assert_eq!((got.out, got.count), (Fact::Unknown, Fit::Untyped));
        assert!(ends_of(&doubt, &maybe, 1, 0, WHOLE).whole);
        let mut over = doubt;
        over[0].closed = true;
        assert!(ends_of(&over, &maybe, 0, 0, WHOLE).whole);
    }

    #[test]
    fn an_excess_is_a_witness_in_any_universe() {
        let links = [
            link(Endpoint::One(0), Endpoint::One(1)),
            link(Endpoint::One(0), Endpoint::One(2)),
        ];
        let partial = Told {
            whole: false,
            lifecycle: true,
        };
        let got = interpret(&links, &[], 0, 0, Some(Ask::AtMostOne), partial);
        assert_eq!(got.count, Fit::Misfit);
    }
}
