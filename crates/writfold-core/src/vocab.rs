//! Law V, vocabulary (#275, RFC 2026-11-30-user-vocabulary): whether a
//! word fits the place it is written in, what a record's places add up
//! to, whether a write is admitted, and whether a KB conforms. Translated
//! and proved (`proofs/Writfold/Vocab.lean`), linked to
//! `proofs/Calculus/Vocabulary.lean`. Reading the declarations and
//! finding a place's two words are tested IO in `writfold-kb`.

use crate::account::search;
use crate::guard::Fact;

mod value;
pub use value::{each, paired, valued};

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
    } else if untyped > 0 || fits == 0 {
        Fact::Unknown
    } else {
        Fact::Met
    }
}

/// What a kind says of its parent (law V over a chain, #292).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Up {
    /// The kind has no `is_a`.
    Root,
    /// Its parent, as an index into the kinds.
    Parent(usize),
    /// Its declaration could not be read: what is above it is not known.
    Unread,
}

/// Whether `kind`, or an ancestor of it, is listed (`Calculus.isA`): a
/// search up the `is_a` chain with fuel equal to the number of kinds, so
/// a cycle ends the search. An index outside `up` is an unread kind and a
/// `listed` that is too short lists nothing. Met when a listed kind was
/// reached; unmet only when the chain was read whole, up to a root.
pub fn is_a(up: &[Up], listed: &[bool], kind: usize) -> Fact {
    let mut at = kind;
    let mut fuel = up.len();
    let mut found = false;
    loop {
        if at < listed.len() && listed[at] {
            found = true;
        }
        if fuel == 0 || at >= up.len() {
            return search(false, found);
        }
        let step = up[at];
        match step {
            Up::Root => return search(true, found),
            Up::Unread => return search(false, found),
            Up::Parent(parent) => {
                at = parent;
                fuel -= 1;
            }
        }
    }
}

/// The shape a field declares. An integer may have either bound open.
#[derive(Clone, Copy)]
pub enum Shape {
    Text,
    Int(Option<i64>, Option<i64>),
    Bool,
    /// Text that is one of a listed set of words.
    OneOf,
}

/// What a record's value is, as read. An integer outside `i64` reads as
/// `Other`.
#[derive(Clone, Copy)]
pub enum Seen {
    Text,
    Int(i64),
    Bool,
    Null,
    Other,
    /// The value could not be read.
    Unread,
}

/// Whether an integer is within bounds, a missing bound being open.
pub fn within(lo: Option<i64>, hi: Option<i64>, value: i64) -> bool {
    let above = match lo {
        None => true,
        Some(bound) => bound <= value,
    };
    let below = match hi {
        None => true,
        Some(bound) => value <= bound,
    };
    above && below
}

/// Whether a value has the shape (`Calculus.typed`), with no coercion
/// between kinds of value. `among`: for `OneOf`, whether the text is one
/// of the listed words. An unread value is not told.
pub fn typed(shape: &Shape, seen: &Seen, among: bool) -> Fact {
    match seen {
        Seen::Unread => Fact::Unknown,
        Seen::Text => match shape {
            Shape::Text => Fact::Met,
            Shape::OneOf => {
                if among {
                    Fact::Met
                } else {
                    Fact::Unmet
                }
            }
            Shape::Int(..) | Shape::Bool => Fact::Unmet,
        },
        Seen::Int(value) => match shape {
            Shape::Int(lo, hi) => {
                if within(*lo, *hi, *value) {
                    Fact::Met
                } else {
                    Fact::Unmet
                }
            }
            Shape::Text | Shape::Bool | Shape::OneOf => Fact::Unmet,
        },
        Seen::Bool => match shape {
            Shape::Bool => Fact::Met,
            Shape::Text | Shape::Int(..) | Shape::OneOf => Fact::Unmet,
        },
        Seen::Null | Seen::Other => Fact::Unmet,
    }
}

/// Which namespace a short name resolved in (`Calculus.scoped`, #298).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    /// Exactly one declaration, in the reference's own namespace.
    Own,
    /// Exactly one, in the root namespace.
    Root,
    /// Two or more at the step that decided: never a choice.
    Ambiguous,
    /// None in either.
    Missing,
}

/// A short name from the counts of its declarations in the reference's
/// own namespace and in the root: the own namespace decides alone when it
/// has any; then the root; no other namespace is read.
pub fn scoped(own: usize, root: usize) -> Scope {
    if own == 1 {
        Scope::Own
    } else if own > 1 {
        Scope::Ambiguous
    } else if root == 1 {
        Scope::Root
    } else if root > 1 {
        Scope::Ambiguous
    } else {
        Scope::Missing
    }
}

/// How a link's written end resolves (`Calculus.Instance.KB.endOf`, law
/// R, #343): said once for the count and for `out:` and `in:`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// A record has it as its ID: that record, whatever other names say.
    Id,
    /// No record has it as its ID, and it is another name of exactly one.
    Name,
    /// Another name of two or more records: never a choice.
    Ambiguous,
    /// Neither: no record here answers to it.
    Missing,
}

/// A written end, from whether a record has it as its ID and how many
/// distinct records it is another name of: the ID decides alone; then the
/// other names, where two are an ambiguity.
pub fn link_end(id: bool, named: usize) -> End {
    if id {
        End::Id
    } else if named == 1 {
        End::Name
    } else if named > 1 {
        End::Ambiguous
    } else {
        End::Missing
    }
}

/// What a counted relation is asked of the ends a subject has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    /// At least one end.
    Some,
    /// No two different ends.
    AtMostOne,
    /// Exactly one end.
    One,
}

/// Whether two of the ends are different. A repeated end counts once.
pub fn differs(ends: &[usize]) -> bool {
    let mut index = 1;
    while index < ends.len() {
        let first = ends[0];
        let here = ends[index];
        if first != here {
            return true;
        }
        index += 1;
    }
    false
}

/// Law V over a count: the resolved targets of a subject's links of one
/// relation. `whole`: every relationship file was parsed and every
/// matching end resolved. An excess is a witness in any universe; a
/// missing end and a single end each need the whole one.
pub fn counted(ask: Ask, whole: bool, ends: &[usize]) -> Fact {
    let some = search(whole, !ends.is_empty());
    let seen = search(whole, differs(ends));
    let most = match seen {
        Fact::Met => Fact::Unmet,
        Fact::Unmet => Fact::Met,
        Fact::Unknown => Fact::Unknown,
    };
    match ask {
        Ask::Some => some,
        Ask::AtMostOne => most,
        Ask::One => match some {
            Fact::Unmet => Fact::Unmet,
            Fact::Met => most,
            Fact::Unknown => match most {
                Fact::Unmet => Fact::Unmet,
                Fact::Met | Fact::Unknown => Fact::Unknown,
            },
        },
    }
}

/// Whether a link counts (`Calculus.Instance.live`, #340), said once for
/// the count and for `out:` and `in:`. `closed`: its status is a built-in
/// closed word, which ends it whatever its lifecycle says; `told`: its
/// relation's lifecycle read (or none is named); `last`: its status is a
/// final state of that lifecycle.
pub fn live(closed: bool, told: bool, last: bool) -> Fact {
    if closed {
        Fact::Unmet
    } else if !told {
        Fact::Unknown
    } else if last {
        Fact::Unmet
    } else {
        Fact::Met
    }
}

/// How a record holds a value for a key, as its raw JSON has it
/// (`Calculus.Instance.Held`).
#[derive(Clone, Copy, Debug)]
pub enum Held {
    Absent,
    Null,
    /// Text that is only white space.
    Blank,
    Text,
    Number,
    Bool,
    /// A list, and whether any item of it is text.
    List(bool),
    Object,
}

/// Whether a key is there (`Calculus.Instance.Held.present`, #340), said
/// once for a `required` place and for `has:`: text that is not blank,
/// any number, or a list with a text item; a boolean only for a key a
/// field declares (`typed`); never `null`, an object or an empty list.
pub fn present(held: Held, typed: bool) -> bool {
    match held {
        Held::Text | Held::Number => true,
        Held::List(text) => text,
        Held::Bool => typed,
        Held::Absent | Held::Null | Held::Blank | Held::Object => false,
    }
}

/// `fit:W` (`Calculus.Instance.fitIs`, #340): met when the record's fit is
/// the word named; an untyped record is a doubt, refused no other word.
pub fn fit_is(fit: Fit, word: Fit) -> Fact {
    if rank(&fit) == rank(&word) {
        Fact::Met
    } else if rank(&fit) == rank(&Fit::Untyped) {
        Fact::Unknown
    } else {
        Fact::Unmet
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

    #[test]
    fn a_chain_is_searched_up_and_a_cycle_ends() {
        let up = [Up::Parent(1), Up::Parent(2), Up::Root, Up::Root];
        assert_eq!(is_a(&up, &[false, false, true, false], 0), Fact::Met);
        assert_eq!(is_a(&up, &[false, false, false, true], 0), Fact::Unmet);
        assert_eq!(is_a(&up, &[true, false, false, false], 0), Fact::Met);
        let cycle = [Up::Parent(1), Up::Parent(0)];
        assert_eq!(is_a(&cycle, &[false, false], 0), Fact::Unknown);
        assert_eq!(is_a(&cycle, &[false, true], 0), Fact::Met);
        let unread = [Up::Parent(1), Up::Unread];
        assert_eq!(is_a(&unread, &[false, false], 0), Fact::Unknown);
        assert_eq!(is_a(&[Up::Root], &[false], 5), Fact::Unknown);
        assert_eq!(is_a(&[Up::Root], &[true], 0), Fact::Met);
        assert_eq!(is_a(&[], &[], 0), Fact::Unknown);
    }

    #[test]
    fn values_are_typed_without_coercion() {
        let int = Shape::Int(Some(0), Some(10));
        assert_eq!(typed(&int, &Seen::Int(10), false), Fact::Met);
        assert_eq!(typed(&int, &Seen::Int(11), false), Fact::Unmet);
        assert_eq!(typed(&int, &Seen::Int(-1), false), Fact::Unmet);
        let below = Shape::Int(None, Some(3));
        assert_eq!(typed(&below, &Seen::Int(-9), false), Fact::Met);
        let above = Shape::Int(Some(3), None);
        assert_eq!(typed(&above, &Seen::Int(99), false), Fact::Met);
        assert_eq!(typed(&int, &Seen::Text, true), Fact::Unmet);
        assert_eq!(typed(&int, &Seen::Bool, true), Fact::Unmet);
        assert_eq!(typed(&Shape::Text, &Seen::Int(1), true), Fact::Unmet);
        assert_eq!(typed(&Shape::Bool, &Seen::Int(1), true), Fact::Unmet);
        assert_eq!(typed(&Shape::Text, &Seen::Text, false), Fact::Met);
        assert_eq!(typed(&Shape::Bool, &Seen::Bool, false), Fact::Met);
        assert_eq!(typed(&Shape::OneOf, &Seen::Text, true), Fact::Met);
        assert_eq!(typed(&Shape::OneOf, &Seen::Text, false), Fact::Unmet);
        assert_eq!(typed(&Shape::OneOf, &Seen::Int(1), true), Fact::Unmet);
        assert_eq!(typed(&Shape::Text, &Seen::Null, true), Fact::Unmet);
        assert_eq!(typed(&Shape::Text, &Seen::Other, true), Fact::Unmet);
        for shape in [Shape::Text, int, Shape::Bool, Shape::OneOf] {
            assert_eq!(typed(&shape, &Seen::Unread, true), Fact::Unknown);
        }
    }

    #[test]
    fn a_short_name_prefers_its_own_namespace() {
        assert_eq!(scoped(1, 1), Scope::Own);
        assert_eq!(scoped(1, 0), Scope::Own);
        assert_eq!(scoped(2, 1), Scope::Ambiguous);
        assert_eq!(scoped(0, 1), Scope::Root);
        assert_eq!(scoped(0, 2), Scope::Ambiguous);
        assert_eq!(scoped(0, 0), Scope::Missing);
    }

    #[test]
    fn a_link_end_is_its_id_first() {
        assert_eq!(link_end(true, 0), End::Id);
        assert_eq!(link_end(true, 2), End::Id);
        assert_eq!(link_end(false, 1), End::Name);
        assert_eq!(link_end(false, 2), End::Ambiguous);
        assert_eq!(link_end(false, 0), End::Missing);
    }

    #[test]
    fn a_link_counts_and_a_key_is_present() {
        for told in [true, false] {
            for last in [true, false] {
                assert_eq!(live(true, told, last), Fact::Unmet);
            }
        }
        assert_eq!(live(false, false, true), Fact::Unknown);
        assert_eq!(live(false, true, true), Fact::Unmet);
        assert_eq!(live(false, true, false), Fact::Met);
        for typed in [true, false] {
            assert!(present(Held::Text, typed) && present(Held::Number, typed));
            assert!(present(Held::List(true), typed) && !present(Held::List(false), typed));
            for held in [Held::Absent, Held::Null, Held::Blank, Held::Object] {
                assert!(!present(held, typed));
            }
            assert_eq!(present(Held::Bool, typed), typed);
        }
        assert_eq!(fit_is(Fit::Misfit, Fit::Misfit), Fact::Met);
        assert_eq!(fit_is(Fit::Fits, Fit::Misfit), Fact::Unmet);
        assert_eq!(fit_is(Fit::Untyped, Fit::Misfit), Fact::Unknown);
        assert_eq!(fit_is(Fit::Untyped, Fit::Untyped), Fact::Met);
    }

    #[test]
    fn the_counts() {
        assert_eq!(counted(Ask::One, true, &[4]), Fact::Met);
        assert_eq!(counted(Ask::One, false, &[4]), Fact::Unknown);
        assert_eq!(counted(Ask::One, true, &[]), Fact::Unmet);
        assert_eq!(counted(Ask::One, false, &[]), Fact::Unknown);
        assert_eq!(counted(Ask::Some, false, &[4]), Fact::Met);
        assert_eq!(counted(Ask::Some, false, &[]), Fact::Unknown);
        assert_eq!(counted(Ask::AtMostOne, true, &[]), Fact::Met);
        assert_eq!(counted(Ask::AtMostOne, false, &[]), Fact::Unknown);
        // a repeated end counts once
        assert_eq!(counted(Ask::One, true, &[4, 4, 4]), Fact::Met);
        // two different ends are an excess, whole or not
        for ask in [Ask::AtMostOne, Ask::One] {
            assert_eq!(counted(ask, true, &[4, 5]), Fact::Unmet);
            assert_eq!(counted(ask, false, &[4, 5]), Fact::Unmet);
            assert_eq!(counted(ask, false, &[4, 4, 5]), Fact::Unmet);
        }
        assert_eq!(counted(Ask::Some, true, &[4, 5]), Fact::Met);
        for ask in [Ask::Some, Ask::AtMostOne, Ask::One] {
            assert_eq!(
                counted(ask, true, &[1, 2, 3]),
                counted(ask, true, &[3, 1, 2])
            );
        }
        assert!(!differs(&[]) && !differs(&[2, 2]) && differs(&[2, 2, 3]));
    }
}
