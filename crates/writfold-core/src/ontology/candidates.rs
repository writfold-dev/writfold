//! The candidates of `Calculus.Ontology.check`, in its order, each kept
//! when [`super::bad`] holds of it: the kinds' (`kindCandidates`), then
//! the relations' (`relationCandidates`), then the lifecycles'
//! (`lifeCandidates`). One loop per function.
use super::{Fault, Field, Kind, Lifecycle, Relation, Vocabulary, bad};
use alloc::vec::Vec;

/// `out` with `f` after it when `f` is true of `v`. A list already as
/// long as a list can be is left as it is, so this never fails; it holds
/// a fault then, so it is never read as well formed.
pub fn keep(v: &Vocabulary, f: Fault, out: Vec<Fault>) -> Vec<Fault> {
    let mut out = out;
    if bad(v, f) && out.len() < usize::MAX {
        out.push(f);
    }
    out
}

/// What is wrong with a vocabulary (`Calculus.Ontology.check`).
pub fn check(v: &Vocabulary) -> Vec<Fault> {
    let out = kinds_faults(v, Vec::new());
    let out = relations_faults(v, out);
    lifes_faults(v, out)
}

/// The kinds' candidates, kind by kind.
pub fn kinds_faults(v: &Vocabulary, out: Vec<Fault>) -> Vec<Fault> {
    let mut out = out;
    let mut i = 0;
    while i < v.kinds.len() {
        out = kind_faults(v, &v.kinds[i], out);
        i += 1;
    }
    out
}

/// One kind's candidates (`kindCandidates`).
pub fn kind_faults(v: &Vocabulary, d: &Kind, out: Vec<Fault>) -> Vec<Fault> {
    let out = keep(v, Fault::KindTwice(d.name), out);
    let out = keep(v, Fault::ChainBroken(d.name), out);
    let out = match d.parent {
        Some(p) => keep(v, Fault::ParentUndeclared(d.name, p), out),
        None => out,
    };
    let out = match d.lifecycle {
        Some(l) => keep(v, Fault::KindLifeUndeclared(d.name, l), out),
        None => out,
    };
    let out = conflict_faults(v, d.name, out);
    fields_faults(v, d.name, &d.fields, out)
}

/// A lifecycle conflict with each kind.
pub fn conflict_faults(v: &Vocabulary, k: usize, out: Vec<Fault>) -> Vec<Fault> {
    let mut out = out;
    let mut i = 0;
    while i < v.kinds.len() {
        out = keep(v, Fault::LifeConflict(k, v.kinds[i].name), out);
        i += 1;
    }
    out
}

/// Each field's candidates.
pub fn fields_faults(v: &Vocabulary, k: usize, fields: &[Field], out: Vec<Fault>) -> Vec<Fault> {
    let mut out = out;
    let mut i = 0;
    while i < fields.len() {
        out = field_faults(v, k, &fields[i], out);
        i += 1;
    }
    out
}

/// One field's candidates.
pub fn field_faults(v: &Vocabulary, k: usize, g: &Field, out: Vec<Fault>) -> Vec<Fault> {
    let out = keep(v, Fault::KeyTwice(k, g.key), out);
    let out = keep(v, Fault::BoundsInverted(k, g.key), out);
    let out = keep(v, Fault::EnumEmpty(k, g.key), out);
    words_faults(v, k, g.key, &g.words, out)
}

/// A word twice, for each word of an enum.
pub fn words_faults(
    v: &Vocabulary,
    k: usize,
    key: usize,
    words: &[usize],
    out: Vec<Fault>,
) -> Vec<Fault> {
    let mut out = out;
    let mut i = 0;
    while i < words.len() {
        out = keep(v, Fault::EnumTwice(k, key, words[i]), out);
        i += 1;
    }
    out
}

/// The relations' candidates, relation by relation.
pub fn relations_faults(v: &Vocabulary, out: Vec<Fault>) -> Vec<Fault> {
    let mut out = out;
    let mut i = 0;
    while i < v.relations.len() {
        out = relation_faults(v, &v.relations[i], out);
        i += 1;
    }
    out
}

/// One relation's candidates (`relationCandidates`).
pub fn relation_faults(v: &Vocabulary, d: &Relation, out: Vec<Fault>) -> Vec<Fault> {
    let out = keep(v, Fault::RelationTwice(d.name), out);
    let out = keep(v, Fault::EndEmpty(d.name), out);
    let out = match d.lifecycle {
        Some(l) => keep(v, Fault::RelationLifeUndeclared(d.name, l), out),
        None => out,
    };
    let out = match &d.src {
        Some(ends) => ends_faults(v, d.name, ends, out),
        None => out,
    };
    match &d.dst {
        Some(ends) => ends_faults(v, d.name, ends, out),
        None => out,
    }
}

/// An end undeclared or twice, for each end.
pub fn ends_faults(v: &Vocabulary, r: usize, ends: &[usize], out: Vec<Fault>) -> Vec<Fault> {
    let mut out = out;
    let mut i = 0;
    while i < ends.len() {
        out = keep(v, Fault::EndUndeclared(r, ends[i]), out);
        out = keep(v, Fault::EndTwice(r, ends[i]), out);
        i += 1;
    }
    out
}

/// The lifecycles' candidates, lifecycle by lifecycle.
pub fn lifes_faults(v: &Vocabulary, out: Vec<Fault>) -> Vec<Fault> {
    let mut out = out;
    let mut i = 0;
    while i < v.lifecycles.len() {
        out = life_faults(v, &v.lifecycles[i], out);
        i += 1;
    }
    out
}

/// One lifecycle's candidates (`lifeCandidates`).
pub fn life_faults(v: &Vocabulary, d: &Lifecycle, out: Vec<Fault>) -> Vec<Fault> {
    let l = d.name;
    let out = keep(v, Fault::LifecycleTwice(l), out);
    let out = keep(v, Fault::StatesEmpty(l), out);
    let out = states_faults(v, l, &d.states, out);
    let out = edges_faults(v, l, &d.edges, out);
    let out = edges_faults(v, l, &d.past, out);
    let out = selfs_faults(v, l, &d.edges, out);
    let out = selfs_faults(v, l, &d.past, out);
    let out = finals_faults(v, l, &d.finals, out);
    needs_faults(v, l, &d.needs, out)
}

/// A state twice, for each state.
pub fn states_faults(v: &Vocabulary, l: usize, states: &[usize], out: Vec<Fault>) -> Vec<Fault> {
    let mut out = out;
    let mut i = 0;
    while i < states.len() {
        out = keep(v, Fault::StateTwice(l, states[i]), out);
        i += 1;
    }
    out
}

/// An edge undeclared, out of a final state or twice, for each edge.
pub fn edges_faults(
    v: &Vocabulary,
    l: usize,
    edges: &[(usize, usize)],
    out: Vec<Fault>,
) -> Vec<Fault> {
    let mut out = out;
    let mut i = 0;
    while i < edges.len() {
        let edge = edges[i];
        out = keep(v, Fault::EdgeUndeclared(l, edge.0, edge.1), out);
        out = keep(v, Fault::EdgeFromFinal(l, edge.0, edge.1), out);
        out = keep(v, Fault::EdgeTwice(l, edge.0, edge.1), out);
        i += 1;
    }
    out
}

/// An edge from a state to itself, for each edge.
pub fn selfs_faults(
    v: &Vocabulary,
    l: usize,
    edges: &[(usize, usize)],
    out: Vec<Fault>,
) -> Vec<Fault> {
    let mut out = out;
    let mut i = 0;
    while i < edges.len() {
        out = keep(v, Fault::EdgeSelf(l, edges[i].0), out);
        i += 1;
    }
    out
}

/// A final state undeclared or twice, for each.
pub fn finals_faults(v: &Vocabulary, l: usize, finals: &[usize], out: Vec<Fault>) -> Vec<Fault> {
    let mut out = out;
    let mut i = 0;
    while i < finals.len() {
        out = keep(v, Fault::FinalUndeclared(l, finals[i]), out);
        out = keep(v, Fault::FinalTwice(l, finals[i]), out);
        i += 1;
    }
    out
}

/// A `[needs]` key that is no edge, for each.
pub fn needs_faults(
    v: &Vocabulary,
    l: usize,
    needs: &[(usize, usize)],
    out: Vec<Fault>,
) -> Vec<Fault> {
    let mut out = out;
    let mut i = 0;
    while i < needs.len() {
        let edge = needs[i];
        out = keep(v, Fault::NeedsNotEdge(l, edge.0, edge.1), out);
        i += 1;
    }
    out
}
