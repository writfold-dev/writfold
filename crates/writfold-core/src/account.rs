//! An accounted universe (#181, RFC 2026-11-27-referents-remainders-sites,
//! law U): each member of something a universal word is said of (the
//! files of a run, the inputs of a packet) is judged, declared out, or
//! left over. A word that claims all of it holds only when nothing is
//! left over ([`whole`]).
//!
//! The mirror is [`search`], a word that claims some member exists
//! ("saw", "found", "declared"): a witness is enough in any universe, and
//! saying there is none needs the whole of it (#229).
//!
//! The dual is [`every`] (#475), a word that claims every member holds:
//! one counterexample refutes it in any universe; holding needs the whole.
//!
//! [`member`] says who may take a member out of the count (#221, RFC
//! 2026-11-29-set-aside-on-the-record): only a statement about its present
//! bytes, and only for a member that was not read and judged.
//!
//! Listing and classing the members is the caller's (tested). In the
//! Charon `start_from` list; `proofs/Writfold/Account.lean` proves the
//! functions and links them to `Calculus.remainder`, `Calculus.whole` and
//! `Calculus.search`.

use crate::guard::Fact;

/// How one member of a universe was accounted for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Member {
    /// Read and judged.
    Judged,
    /// Out of the universe by a declared rule (a dot-name).
    DeclaredOut,
    /// Neither: left over.
    Remainder,
}

/// How one member is accounted: `read`, it was read and judged;
/// `stated`, a statement on the record sets it aside; `about_present`,
/// that statement is about its bytes as they are now. A read member is
/// judged whatever was stated; a statement never judges a member.
pub fn member(read: bool, stated: bool, about_present: bool) -> Member {
    if read {
        Member::Judged
    } else if stated && about_present {
        Member::DeclaredOut
    } else {
        Member::Remainder
    }
}

/// Whether a member is left over.
pub fn left(m: Member) -> bool {
    match m {
        Member::Remainder => true,
        Member::Judged | Member::DeclaredOut => false,
    }
}

/// How many members are left over.
pub fn remainder(members: &[Member]) -> usize {
    let mut count = 0;
    let mut index = 0;
    while index < members.len() {
        if left(members[index]) {
            count += 1;
        }
        index += 1;
    }
    count
}

/// Nothing is left over.
pub fn whole(members: &[Member]) -> bool {
    remainder(members) == 0
}

/// An existential word over a universe: met when a witness was found,
/// unmet only when the universe was read whole, otherwise unknown.
pub fn search(whole: bool, found: bool) -> Fact {
    if found {
        Fact::Met
    } else if whole {
        Fact::Unmet
    } else {
        Fact::Unknown
    }
}

/// A universal word over a universe (#475): "every live candidate is
/// ready". Unmet by one counterexample in any universe, met only over a
/// universe read whole (nothing left over to hide one), otherwise
/// unknown. The dual of [`search`]: `every(w, c)` is `search(w, c)` with
/// met and unmet exchanged.
pub fn every(whole: bool, counter: bool) -> Fact {
    if counter {
        Fact::Unmet
    } else if whole {
        Fact::Met
    } else {
        Fact::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_universe_never_says_none() {
        assert_eq!(search(false, true), Fact::Met);
        assert_eq!(search(true, true), Fact::Met);
        assert_eq!(search(true, false), Fact::Unmet);
        assert_eq!(search(false, false), Fact::Unknown);
    }

    #[test]
    fn one_counterexample_refutes_and_holding_needs_the_whole() {
        assert_eq!(every(false, true), Fact::Unmet);
        assert_eq!(every(true, true), Fact::Unmet);
        assert_eq!(every(true, false), Fact::Met);
        assert_eq!(every(false, false), Fact::Unknown);
    }

    #[test]
    fn only_a_statement_about_present_bytes_sets_an_unread_member_aside() {
        use Member::*;
        for (s, p) in [(false, false), (false, true), (true, false), (true, true)] {
            assert_eq!(member(true, s, p), Judged);
        }
        assert_eq!(member(false, true, true), DeclaredOut);
        assert_eq!(member(false, true, false), Remainder);
        assert_eq!(member(false, false, true), Remainder);
    }

    #[test]
    fn the_remainder_counts_only_what_is_left_over() {
        use Member::*;
        assert_eq!(remainder(&[]), 0);
        assert!(whole(&[Judged, DeclaredOut]));
        assert_eq!(remainder(&[Remainder, Judged, Remainder, DeclaredOut]), 2);
        assert!(!whole(&[Judged, Remainder]));
    }
}
