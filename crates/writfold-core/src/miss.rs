//! A reported lookup miss as an alias proposal (#22, law R; RFC
//! `docs/rfcs/2026-11-21-reviewed-lookup-misses.md`). After finding a
//! record some other way, the caller reports the phrase it tried and the
//! record it meant (`kb propose alias TARGET --phrase P`). The phrase is
//! looked up again against the current KB; [`propose`] decides from that
//! lookup whether the pair is a miss an alias would fix, and [`accept`]
//! decides, when the proposal is accepted, whether the alias is written.
//!
//! The caller numbers the records (equal numbers for the same record),
//! resolves the target (an unknown or ambiguous one is refused before
//! the kernel), drops suggestions (a suggestion is neither a hit nor an
//! identified target), reads the files and writes the alias under the
//! write lock. Translated and proved (`proofs/Writfold/Miss.lean`);
//! `propose` is linked to `Calculus.nameable`.

/// How many of `find`'s first rows count: a target among them was found,
/// not missed (the `hit@5` of `find --eval`).
pub const FIRST: usize = 5;

/// What [`propose`] decides for a reported pair.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Offer {
    /// A miss an alias would fix: queue the proposal.
    Offer,
    /// The phrase already resolves exactly, to one record or several: an
    /// alias would collide with that name.
    Named,
    /// The target is among the first [`FIRST`] rows: not a miss.
    Found,
    /// The target's record cannot carry the `aliases` key.
    Ineligible,
}

/// Whether `target` is among the first [`FIRST`] of `hits`.
pub fn found(hits: &[u32], target: u32) -> bool {
    let mut i = 0;
    while i < hits.len() && i < FIRST {
        if hits[i] == target {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether a reported pair becomes a proposal. `hits` are the records of
/// `find`'s actual rows for the phrase, in order; `target` the record the
/// caller identified; `eligible` whether that record can carry the
/// `aliases` key; `exact` how many records the phrase already resolves to
/// exactly (by ID, ticket, typed ID or alias). An offer only for an
/// eligible target missing from the first [`FIRST`] rows of a phrase that
/// names nothing.
pub fn propose(hits: &[u32], target: u32, eligible: bool, exact: usize) -> Offer {
    if exact > 0 {
        Offer::Named
    } else if found(hits, target) {
        Offer::Found
    } else if !eligible {
        Offer::Ineligible
    } else {
        Offer::Offer
    }
}

/// Who the phrase names exactly when a proposal is accepted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Owner {
    /// Nothing: the phrase resolves to no record.
    Nobody,
    /// The target alone, by this very alias (a retry after the write).
    This,
    /// Any other exact name: another record, several records, or the
    /// target by a name that is not this alias.
    Other,
}

/// What [`accept`] decides.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Accept {
    /// Write the alias on the target.
    Apply,
    /// The alias is already on the target alone: clear the proposal,
    /// write nothing.
    AlreadyApplied,
    /// Keep the record and the proposal as they are.
    Refuse,
}

/// Whether an accepted proposal writes its alias. `eligible_now` is
/// [`propose`] over the current KB (`Offer`); `pin_matches` whether the
/// target's bytes are those seen when it was proposed. Only an unclaimed
/// phrase, still a miss, on the unchanged target is written; exact
/// ownership by the target alone through this alias is a retry; any
/// other owner refuses.
pub fn accept(owner: Owner, eligible_now: bool, pin_matches: bool) -> Accept {
    match owner {
        Owner::This => Accept::AlreadyApplied,
        Owner::Nobody => {
            if eligible_now && pin_matches {
                Accept::Apply
            } else {
                Accept::Refuse
            }
        }
        Owner::Other => Accept::Refuse,
    }
}

#[cfg(test)]
mod tests {
    use super::{Accept, Offer, Owner, accept, propose};

    #[test]
    fn rank_five_is_found_and_rank_six_is_missed() {
        let hits = [1, 2, 3, 4, 9, 7];
        assert_eq!(propose(&hits, 9, true, 0), Offer::Found);
        assert_eq!(propose(&hits, 7, true, 0), Offer::Offer);
        assert_eq!(propose(&[], 7, true, 0), Offer::Offer);
    }

    #[test]
    fn a_phrase_that_names_a_record_is_never_offered() {
        assert_eq!(propose(&[], 7, true, 1), Offer::Named);
        assert_eq!(propose(&[], 7, true, 2), Offer::Named);
        assert_eq!(propose(&[], 7, false, 0), Offer::Ineligible);
    }

    #[test]
    fn accept_applies_only_unclaimed_unchanged_and_still_missed() {
        assert_eq!(accept(Owner::Nobody, true, true), Accept::Apply);
        assert_eq!(accept(Owner::Nobody, true, false), Accept::Refuse);
        assert_eq!(accept(Owner::Nobody, false, true), Accept::Refuse);
        assert_eq!(accept(Owner::This, false, false), Accept::AlreadyApplied);
        assert_eq!(accept(Owner::Other, true, true), Accept::Refuse);
    }
}
