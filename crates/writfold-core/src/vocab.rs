//! Law V, vocabulary (#275, RFC 2026-11-30-user-vocabulary): whether a
//! word fits the place it is written in, what a record's places add up
//! to, whether a write is admitted, and whether a KB conforms. Translated
//! and proved (`proofs/Writfold/Vocab.lean`), linked to
//! `proofs/Calculus/Vocabulary.lean`. Reading the declarations and
//! finding a place's two words are tested IO in `writfold-kb`.

use crate::account::search;
use crate::guard::Fact;

pub mod graph;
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

/// A written end when some record files may not have read
/// (`Calculus.Instance.KB.endTold`, law R, #1789): `claimed` is whether an
/// unread file may claim the text as an ID before the record that offers it;
/// `whole` is whether no unread file can change non-ID names.
pub fn link_end_told(claimed: bool, whole: bool, id: bool, named: usize) -> End {
    if claimed {
        End::Ambiguous
    } else if id {
        End::Id
    } else if whole {
        link_end(false, named)
    } else {
        End::Ambiguous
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

/// Whether a key is there (`Calculus.Instance.Held.presence`, #1660), said
/// once for a `required` place and for `has:`: `typed` is whether a field
/// that read declares the key, `whole` whether the record's kind chain read
/// to a root. While it did not, an untyped boolean may be typed by an
/// unread ancestor and is unknown instead of unmet.
pub fn presence(held: Held, typed: bool, whole: bool) -> Fact {
    let read = present(held, typed);
    let if_typed = present(held, true);
    if typed || whole || read == if_typed {
        search(true, read)
    } else {
        Fact::Unknown
    }
}

/// The counted place of one relation on an asset (#1660): when the relation's
/// `from` takes the asset, `placed(Met, count)`; when whether it takes the
/// asset cannot be told (`Unknown`), `Untyped`; when it does not (`Unmet`),
/// `Free`.
pub fn count_fit(takes: Fact, count: Fact) -> Fit {
    match takes {
        Fact::Met => placed(Fact::Met, count),
        Fact::Unknown => Fit::Untyped,
        Fact::Unmet => Fit::Free,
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
mod tests;
