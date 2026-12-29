//! Law V over a whole vocabulary (#331, RFC
//! 2026-12-02-vocabulary-assurance-boundary): what is wrong with the
//! declarations that read, as `Calculus.Ontology.check` says it. Every
//! name (a kind, relation or lifecycle, a field key, an enum word, a
//! state) is an index the caller interned; two names are the same exactly
//! when their indices are. [`check`] lists the faults in the order of
//! `check`'s candidates and keeps a fault exactly when [`bad`] holds of
//! it, so the list equals the Lean checker's, not only as a set
//! (`proofs/Writfold/Ontology.lean`, `wf_check_implements`); an empty
//! list is `WF` (`wf_check_sound`, `wf_check_complete`). [`well_formed`]
//! is the verdict: a fault says no, and a vocabulary that did not read
//! whole is never yes. Interning the names, attaching paths, lines and
//! suggested fixes to a fault, and choosing which consequence to show are
//! tested IO in `writfold-kb` (`vocab/wf.rs`).

mod candidates;
mod search;
#[cfg(test)]
mod tests;

use crate::account::search as found_in;
use crate::guard::Fact;
use crate::vocab::Shape;
pub use candidates::check;
pub use search::{climb, up};
use search::{conflict_any, count_id, count_keys, count_kinds, count_lifes, count_pair};
use search::{count_relations, fields_any, kinds_any, lifes_any, relations_any};

/// A `[field.k]` table: its key, the shape of its value, and for an enum
/// the words it lists.
pub struct Field {
    pub key: usize,
    pub shape: Shape,
    pub words: alloc::vec::Vec<usize>,
}

/// An asset kind: its name, its `is_a`, its `lifecycle` and its fields.
pub struct Kind {
    pub name: usize,
    pub parent: Option<usize>,
    pub lifecycle: Option<usize>,
    pub fields: alloc::vec::Vec<Field>,
}

/// A relation: its name, its `from` and `to` (none: any kind) and its
/// `lifecycle`.
pub struct Relation {
    pub name: usize,
    pub src: Option<alloc::vec::Vec<usize>>,
    pub dst: Option<alloc::vec::Vec<usize>>,
    pub lifecycle: Option<usize>,
}

/// A lifecycle: its states, its `edges` and `past` as `(from, to)`, its
/// `final` states and the edges its `[needs]` keys name.
pub struct Lifecycle {
    pub name: usize,
    pub states: alloc::vec::Vec<usize>,
    pub edges: alloc::vec::Vec<(usize, usize)>,
    pub past: alloc::vec::Vec<(usize, usize)>,
    pub finals: alloc::vec::Vec<usize>,
    pub needs: alloc::vec::Vec<(usize, usize)>,
}

/// Every declaration that read. Each directory has its own `whole` flag:
/// listed and every file in it read, so an absence there is a missing
/// declaration and not an unread file (#1660).
pub struct Vocabulary {
    pub kinds: alloc::vec::Vec<Kind>,
    pub relations: alloc::vec::Vec<Relation>,
    pub lifecycles: alloc::vec::Vec<Lifecycle>,
    pub kinds_whole: bool,
    pub relations_whole: bool,
    pub lifecycles_whole: bool,
}

/// One mistake, naming what it is about: `Calculus.Ontology.Fault`, one
/// variant per constructor, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fault {
    KindTwice(usize),
    RelationTwice(usize),
    LifecycleTwice(usize),
    /// A kind and the parent it names.
    ParentUndeclared(usize, usize),
    ChainBroken(usize),
    KindLifeUndeclared(usize, usize),
    RelationLifeUndeclared(usize, usize),
    EndEmpty(usize),
    EndUndeclared(usize, usize),
    EndTwice(usize, usize),
    /// A kind and a field key.
    KeyTwice(usize, usize),
    BoundsInverted(usize, usize),
    EnumEmpty(usize, usize),
    /// A kind, a field key and a word.
    EnumTwice(usize, usize, usize),
    /// A kind and a kind in its chain.
    LifeConflict(usize, usize),
    StatesEmpty(usize),
    StateTwice(usize, usize),
    /// A lifecycle and an edge.
    EdgeUndeclared(usize, usize, usize),
    EdgeSelf(usize, usize),
    EdgeFromFinal(usize, usize, usize),
    EdgeTwice(usize, usize, usize),
    FinalUndeclared(usize, usize),
    FinalTwice(usize, usize),
    NeedsNotEdge(usize, usize, usize),
}

/// A pair of bounds given the wrong way round.
pub fn inverted(shape: &Shape) -> bool {
    match shape {
        Shape::Int(lo, hi) => match lo {
            Some(low) => match hi {
                Some(high) => *high < *low,
                None => false,
            },
            None => false,
        },
        Shape::Text | Shape::Bool | Shape::OneOf => false,
    }
}

/// Whether a declaration names a lifecycle other than the one another
/// names: both name one, and not the same.
pub fn differ(a: Option<usize>, b: Option<usize>) -> bool {
    match a {
        Some(x) => match b {
            Some(y) => x != y,
            None => false,
        },
        None => false,
    }
}

/// What a kind declaration witnesses of a fault (`Fault.bad`'s inner
/// test over `v.kinds`).
pub fn kind_hit(v: &Vocabulary, d: &Kind, f: Fault) -> bool {
    match f {
        Fault::ParentUndeclared(k, p) => {
            d.name == k
                && match d.parent {
                    Some(q) => q == p,
                    None => false,
                }
        }
        Fault::ChainBroken(k) => d.name == k && !climb(v, k, k).1,
        Fault::KindLifeUndeclared(k, l) => {
            d.name == k
                && match d.lifecycle {
                    Some(m) => m == l,
                    None => false,
                }
        }
        Fault::KeyTwice(k, key) => d.name == k && 1 < count_keys(&d.fields, key),
        Fault::BoundsInverted(k, _) | Fault::EnumEmpty(k, _) | Fault::EnumTwice(k, _, _) => {
            d.name == k && fields_any(&d.fields, f)
        }
        Fault::LifeConflict(k, a) => d.name == k && conflict_any(v, d.lifecycle, k, a),
        Fault::KindTwice(..)
        | Fault::RelationTwice(..)
        | Fault::LifecycleTwice(..)
        | Fault::RelationLifeUndeclared(..)
        | Fault::EndEmpty(..)
        | Fault::EndUndeclared(..)
        | Fault::EndTwice(..)
        | Fault::StatesEmpty(..)
        | Fault::StateTwice(..)
        | Fault::EdgeUndeclared(..)
        | Fault::EdgeSelf(..)
        | Fault::EdgeFromFinal(..)
        | Fault::EdgeTwice(..)
        | Fault::FinalUndeclared(..)
        | Fault::FinalTwice(..)
        | Fault::NeedsNotEdge(..) => false,
    }
}

/// What a field witnesses of a fault.
pub fn field_hit(g: &Field, f: Fault) -> bool {
    match f {
        Fault::BoundsInverted(_, key) => g.key == key && inverted(&g.shape),
        Fault::EnumEmpty(_, key) => {
            g.key == key && matches!(g.shape, Shape::OneOf) && g.words.is_empty()
        }
        Fault::EnumTwice(_, key, w) => {
            g.key == key && matches!(g.shape, Shape::OneOf) && 1 < count_id(&g.words, w)
        }
        Fault::KindTwice(..)
        | Fault::RelationTwice(..)
        | Fault::LifecycleTwice(..)
        | Fault::ParentUndeclared(..)
        | Fault::ChainBroken(..)
        | Fault::KindLifeUndeclared(..)
        | Fault::RelationLifeUndeclared(..)
        | Fault::EndEmpty(..)
        | Fault::EndUndeclared(..)
        | Fault::EndTwice(..)
        | Fault::KeyTwice(..)
        | Fault::LifeConflict(..)
        | Fault::StatesEmpty(..)
        | Fault::StateTwice(..)
        | Fault::EdgeUndeclared(..)
        | Fault::EdgeSelf(..)
        | Fault::EdgeFromFinal(..)
        | Fault::EdgeTwice(..)
        | Fault::FinalUndeclared(..)
        | Fault::FinalTwice(..)
        | Fault::NeedsNotEdge(..) => false,
    }
}

/// A word of an end given, or none.
fn end_count(end: &Option<alloc::vec::Vec<usize>>, n: usize) -> usize {
    match end {
        Some(ends) => count_id(ends, n),
        None => 0,
    }
}

/// An end given and empty.
fn end_empty(end: &Option<alloc::vec::Vec<usize>>) -> bool {
    match end {
        Some(ends) => ends.is_empty(),
        None => false,
    }
}

/// What a relation declaration witnesses of a fault.
pub fn relation_hit(d: &Relation, f: Fault) -> bool {
    match f {
        Fault::RelationLifeUndeclared(r, l) => {
            d.name == r
                && match d.lifecycle {
                    Some(m) => m == l,
                    None => false,
                }
        }
        Fault::EndEmpty(r) => d.name == r && (end_empty(&d.src) || end_empty(&d.dst)),
        Fault::EndUndeclared(r, n) => {
            d.name == r && (0 < end_count(&d.src, n) || 0 < end_count(&d.dst, n))
        }
        Fault::EndTwice(r, n) => {
            d.name == r && (1 < end_count(&d.src, n) || 1 < end_count(&d.dst, n))
        }
        Fault::KindTwice(..)
        | Fault::RelationTwice(..)
        | Fault::LifecycleTwice(..)
        | Fault::ParentUndeclared(..)
        | Fault::ChainBroken(..)
        | Fault::KindLifeUndeclared(..)
        | Fault::KeyTwice(..)
        | Fault::BoundsInverted(..)
        | Fault::EnumEmpty(..)
        | Fault::EnumTwice(..)
        | Fault::LifeConflict(..)
        | Fault::StatesEmpty(..)
        | Fault::StateTwice(..)
        | Fault::EdgeUndeclared(..)
        | Fault::EdgeSelf(..)
        | Fault::EdgeFromFinal(..)
        | Fault::EdgeTwice(..)
        | Fault::FinalUndeclared(..)
        | Fault::FinalTwice(..)
        | Fault::NeedsNotEdge(..) => false,
    }
}

/// An edge is in `edges` or in `past`.
fn listed(d: &Lifecycle, a: usize, b: usize) -> bool {
    0 < count_pair(&d.edges, a, b) || 0 < count_pair(&d.past, a, b)
}

/// What a lifecycle declaration witnesses of a fault.
pub fn life_hit(d: &Lifecycle, f: Fault) -> bool {
    match f {
        Fault::StatesEmpty(l) => d.name == l && d.states.is_empty(),
        Fault::StateTwice(l, s) => d.name == l && 1 < count_id(&d.states, s),
        Fault::EdgeUndeclared(l, a, b) => {
            d.name == l
                && listed(d, a, b)
                && (count_id(&d.states, a) == 0 || count_id(&d.states, b) == 0)
        }
        Fault::EdgeSelf(l, s) => d.name == l && listed(d, s, s),
        Fault::EdgeFromFinal(l, a, b) => {
            d.name == l && listed(d, a, b) && 0 < count_id(&d.finals, a)
        }
        Fault::EdgeTwice(l, a, b) => {
            d.name == l && (1 < count_pair(&d.edges, a, b) || 1 < count_pair(&d.past, a, b))
        }
        Fault::FinalUndeclared(l, s) => {
            d.name == l && 0 < count_id(&d.finals, s) && count_id(&d.states, s) == 0
        }
        Fault::FinalTwice(l, s) => d.name == l && 1 < count_id(&d.finals, s),
        Fault::NeedsNotEdge(l, a, b) => {
            d.name == l && 0 < count_pair(&d.needs, a, b) && !listed(d, a, b)
        }
        Fault::KindTwice(..)
        | Fault::RelationTwice(..)
        | Fault::LifecycleTwice(..)
        | Fault::ParentUndeclared(..)
        | Fault::ChainBroken(..)
        | Fault::KindLifeUndeclared(..)
        | Fault::RelationLifeUndeclared(..)
        | Fault::EndEmpty(..)
        | Fault::EndUndeclared(..)
        | Fault::EndTwice(..)
        | Fault::KeyTwice(..)
        | Fault::BoundsInverted(..)
        | Fault::EnumEmpty(..)
        | Fault::EnumTwice(..)
        | Fault::LifeConflict(..) => false,
    }
}

/// Whether a fault is true of the vocabulary (`Calculus.Ontology.Fault.bad`).
pub fn bad(v: &Vocabulary, f: Fault) -> bool {
    match f {
        Fault::KindTwice(n) => 1 < count_kinds(v, n),
        Fault::RelationTwice(n) => 1 < count_relations(v, n),
        Fault::LifecycleTwice(n) => 1 < count_lifes(v, n),
        Fault::ParentUndeclared(_, p) => v.kinds_whole && kinds_any(v, f) && count_kinds(v, p) == 0,
        Fault::ChainBroken(_) => v.kinds_whole && kinds_any(v, f),
        Fault::KindLifeUndeclared(_, l) => {
            v.lifecycles_whole && kinds_any(v, f) && count_lifes(v, l) == 0
        }
        Fault::RelationLifeUndeclared(_, l) => {
            v.lifecycles_whole && relations_any(v, f) && count_lifes(v, l) == 0
        }
        Fault::EndUndeclared(_, n) => {
            v.kinds_whole && relations_any(v, f) && count_kinds(v, n) == 0
        }
        Fault::KeyTwice(..)
        | Fault::BoundsInverted(..)
        | Fault::EnumEmpty(..)
        | Fault::EnumTwice(..)
        | Fault::LifeConflict(..) => kinds_any(v, f),
        Fault::EndEmpty(_) | Fault::EndTwice(..) => relations_any(v, f),
        Fault::StatesEmpty(_)
        | Fault::StateTwice(..)
        | Fault::EdgeUndeclared(..)
        | Fault::EdgeSelf(..)
        | Fault::EdgeFromFinal(..)
        | Fault::EdgeTwice(..)
        | Fault::FinalUndeclared(..)
        | Fault::FinalTwice(..)
        | Fault::NeedsNotEdge(..) => lifes_any(v, f),
    }
}

/// The verdict on a vocabulary: unmet when a fault was found; else met
/// only when it was read whole; else unknown. A vocabulary that did not
/// read is never a well-formed empty one (`Tri.not` of `search`).
pub fn well_formed(whole: bool, faulty: bool) -> Fact {
    match found_in(whole, faulty) {
        Fact::Met => Fact::Unmet,
        Fact::Unmet => Fact::Met,
        Fact::Unknown => Fact::Unknown,
    }
}

pub mod asset_fields;
