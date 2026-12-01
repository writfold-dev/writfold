//! Law V, vocabulary (#275, RFC 2026-11-30-user-vocabulary): whether a
//! word fits the place it is written in, what a record's places add up
//! to, whether a write is admitted, and whether a KB conforms. Translated
//! and proved (`proofs/Writfold/Vocab.lean`), linked to
//! `proofs/Calculus/Vocabulary.lean`. Reading the declarations and
//! finding a place's two words are tested IO in `writfold-kb`.

use crate::guard::Fact;

/// What a vocabulary says of a word, or of a record.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fit {
    /// No declaration speaks of it.
    Free,
    Fits,
    /// A declaration speaks of it and does not list it.
    Misfit,
    /// It could not be told.
    Untyped,
}

/// Law V: one word in one place. `declared`: does any declaration speak
/// of the place; `listed`: is the word among those it lists. Each is a
/// search: "no" needs every declaration read.
pub fn placed(declared: Fact, listed: Fact) -> Fit {
    match declared {
        Fact::Unmet => Fit::Free,
        Fact::Unknown => Fit::Untyped,
        Fact::Met => match listed {
            Fact::Met => Fit::Fits,
            Fact::Unmet => Fit::Misfit,
            Fact::Unknown => Fit::Untyped,
        },
    }
}

/// A fit's place in the order `all` reads them.
pub fn rank(fit: &Fit) -> u8 {
    match fit {
        Fit::Free => 0,
        Fit::Fits => 1,
        Fit::Untyped => 2,
        Fit::Misfit => 3,
    }
}

/// Whether no place has the fit `wanted`.
pub fn absent(places: &[Fit], wanted: &Fit) -> bool {
    let mut index = 0;
    while index < places.len() {
        if rank(&places[index]) == rank(wanted) {
            return false;
        }
        index += 1;
    }
    true
}

/// A record's fit from its places: one misfit decides; else one untyped
/// place; else it fits if any place was judged; else it is free.
pub fn all(places: &[Fit]) -> Fit {
    if !absent(places, &Fit::Misfit) {
        Fit::Misfit
    } else if !absent(places, &Fit::Untyped) {
        Fit::Untyped
    } else if !absent(places, &Fit::Fits) {
        Fit::Fits
    } else {
        Fit::Free
    }
}

/// Whether a write of a record with this fit is admitted: nothing
/// declared refuses it.
pub fn admits(fit: &Fit) -> bool {
    match fit {
        Fit::Free | Fit::Fits => true,
        Fit::Misfit | Fit::Untyped => false,
    }
}

/// "The KB conforms", from the counts of the records judged: any misfit
/// is unmet; else any untyped record is unknown; else none that fits is
/// unknown (nothing was judged); else met.
pub fn conforms(fits: usize, misfits: usize, untyped: usize) -> Fact {
    if misfits > 0 {
        Fact::Unmet
    } else if untyped > 0 {
        Fact::Unknown
    } else if fits == 0 {
        Fact::Unknown
    } else {
        Fact::Met
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables() {
        assert_eq!(placed(Fact::Unmet, Fact::Unknown), Fit::Free);
        assert_eq!(placed(Fact::Unknown, Fact::Met), Fit::Untyped);
        assert_eq!(placed(Fact::Met, Fact::Met), Fit::Fits);
        assert_eq!(placed(Fact::Met, Fact::Unmet), Fit::Misfit);
        assert_eq!(placed(Fact::Met, Fact::Unknown), Fit::Untyped);
        assert_eq!(all(&[]), Fit::Free);
        assert_eq!(all(&[Fit::Fits, Fit::Untyped, Fit::Misfit]), Fit::Misfit);
        assert_eq!(all(&[Fit::Free, Fit::Untyped, Fit::Fits]), Fit::Untyped);
        assert_eq!(all(&[Fit::Free, Fit::Fits]), Fit::Fits);
        assert!(admits(&Fit::Free) && !admits(&Fit::Untyped));
        assert_eq!(conforms(0, 0, 0), Fact::Unknown);
        assert_eq!(conforms(3, 0, 1), Fact::Unknown);
        assert_eq!(conforms(3, 1, 1), Fact::Unmet);
        assert_eq!(conforms(3, 0, 0), Fact::Met);
    }
}
