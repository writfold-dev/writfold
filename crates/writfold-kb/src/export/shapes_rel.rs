//! `kb export --shapes`, the relations and lifecycles (#330). A relation
//! is an `rdf:Property` (its direct edge) and the class of its
//! relationship records; `from` and `to` are `sh:class` on the record's
//! ends (`sh:or` of several), never `rdfs:domain` or `rdfs:range`; a
//! lifecycle's states are `sh:in` on the record's status; `each_from` is
//! a count on the direct edge, put on each `from` kind (every root kind
//! when `from` is any kind). A lifecycle's changes, gates and invariants
//! are set out. An end that does not resolve leaves the relation over.
//! Tested IO.
use super::names::{Names, a, rdfs, sh};
use super::nt::{Graph, Term, blank, int, text};
use super::profile::Entry;
use super::shapes::{property, resolved, unread};
use crate::vocab::places_rel::Table;
use crate::vocab::{EachFrom, Parsed, Relation, Vocabulary, Words};
use crate::write::record::LINK_TYPES;

/// Every relation, and the built-in types no file declares; whether each
/// file was carried.
pub fn relations(
    v: &Vocabulary,
    (n, g): (&Names, &mut Graph),
    kinds: &[bool],
    out: &mut Vec<Entry>,
) -> Vec<bool> {
    let mut kept = Vec::with_capacity(v.relations.files.len());
    for file in &v.relations.files {
        kept.push(relation(v, (n, &mut *g), (kinds, file), out));
    }
    for ty in LINK_TYPES.iter().filter(|t| v.relations.get(t).is_none()) {
        g.add(
            &n.relation(ty),
            &a(),
            &super::nt::iri(super::nt::RDF, "Property"),
        );
        g.add(&n.relationship(ty), &a(), &rdfs("Class"));
        out.push(Entry::new(
            &format!("relation:{ty}"),
            "relation",
            "built-in",
        ));
    }
    kept
}

/// The kinds an end lists, qualified, or why one does not resolve.
fn end(v: &Vocabulary, kinds: &[bool], ns: &str, words: &Words) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for word in &words.words {
        match resolved(&v.kinds, ns, word) {
            Some((at, q)) if kinds.get(at).copied().unwrap_or(false) => out.push(q),
            Some((_, q)) => return Err(format!("its end kind {q} is not carried")),
            None => {
                return Err(format!(
                    "its end {word} does not resolve to one kind that reads"
                ));
            }
        }
    }
    Ok(out)
}

fn relation(
    v: &Vocabulary,
    (n, g): (&Names, &mut Graph),
    (kinds, file): (&[bool], &Parsed<Relation>),
    out: &mut Vec<Entry>,
) -> bool {
    let (q, entity) = (file.qname(), format!("relation:{}", file.qname()));
    let r = match &file.value {
        Ok(r) => r,
        Err(p) => {
            out.push(unread(&entity, "relation", p));
            return false;
        }
    };
    let entry = |c, w: &str| Entry::new(&entity, c, w).at(&r.at.path, r.at.line);
    let ends = |w: &Option<Words>| w.as_ref().map(|w| end(v, kinds, &file.ns, w)).transpose();
    let table = Table::of(v, &file.ns, r.lifecycle.as_deref());
    let (from, to) = match (ends(&r.from), ends(&r.to), &table) {
        (Err(why), _, _) | (_, Err(why), _) => {
            out.push(entry("relation", &q).left(why));
            return false;
        }
        (_, _, Table::Unread) => {
            let why = "its lifecycle does not read or is not declared: which links are live cannot be told";
            out.push(entry("relation", &q).left(why));
            return false;
        }
        (Ok(from), Ok(to), _) => (from, to),
    };
    let (edge, class) = (n.relation(&q), n.relationship(&q));
    g.add(&edge, &a(), &super::nt::iri(super::nt::RDF, "Property"));
    g.add(&class, &a(), &rdfs("Class"));
    g.add(&class, &a(), &sh("NodeShape"));
    out.push(entry("relation", &q));
    if !r.description.is_empty() {
        g.add(&edge, &rdfs("comment"), &text(&r.description));
        out.push(entry("description", ""));
    }
    for (side, list) in [("from", &from), ("to", &to)] {
        if let Some(list) = list {
            ends_shape((n, &mut *g), &class, (&entity, side), list);
            out.push(entry("ends", &format!("{side}={}", list.join(","))));
        }
    }
    if let Table::Declared(l) = table {
        let seed = format!("{entity}\nstates");
        let states: Vec<Term> = l.states.iter().map(|s| text(s)).collect();
        let list = g.list(&seed, &states);
        let parts = [(sh("path"), n.of_record("status")), (sh("in"), list)];
        property(g, &class, &seed, &parts);
        out.push(entry("states", &l.name));
    }
    if let Some(each) = &r.each_from {
        let subjects = from.unwrap_or_else(|| roots(v, kinds));
        counted((n, g), (&entity, &q), each.value, &subjects);
        out.push(entry("each_from", each.value.word()));
    }
    true
}

/// `sh:class` on one end of the relation's records.
fn ends_shape(
    (n, g): (&Names, &mut Graph),
    class: &Term,
    (entity, side): (&str, &str),
    list: &[String],
) {
    let seed = format!("{entity}\n{side}");
    let path = (sh("path"), n.of_record(side));
    match list {
        [one] => property(g, class, &seed, &[path, (sh("class"), n.kind(one))]),
        many => {
            let mut options = Vec::with_capacity(many.len());
            for (i, kind) in many.iter().enumerate() {
                let node = blank(&format!("{seed}\nor {i}"));
                g.add(&node, &sh("class"), &n.kind(kind));
                options.push(node);
            }
            let or = g.list(&format!("{seed}\nor"), &options);
            property(g, class, &seed, &[path, (sh("or"), or)]);
        }
    }
}

/// The kinds a relation with `from` = any kind is counted on: every root
/// kind carried, whose shapes every carried kind inherits.
fn roots(v: &Vocabulary, kinds: &[bool]) -> Vec<String> {
    let mut out = Vec::new();
    for (at, file) in v.kinds.files.iter().enumerate() {
        let root = file.value.as_ref().is_ok_and(|k| k.is_a.is_none());
        if root && kinds.get(at).copied().unwrap_or(false) {
            out.push(file.qname());
        }
    }
    out
}

/// `each_from` as a count of the direct edge on each subject kind.
fn counted((n, g): (&Names, &mut Graph), (entity, q): (&str, &str), each: EachFrom, on: &[String]) {
    let mut parts = vec![(sh("path"), n.relation(q))];
    if matches!(each, EachFrom::One | EachFrom::Some) {
        parts.push((sh("minCount"), int(1)));
    }
    if matches!(each, EachFrom::One | EachFrom::AtMostOne) {
        parts.push((sh("maxCount"), int(1)));
    }
    for kind in on {
        let seed = format!("{entity}\neach_from\n{kind}");
        property(g, &n.kind(kind), &seed, &parts);
    }
}

/// Each lifecycle: its states carried (as `sh:in` where a kind or a
/// relation names it); its changes, gates and invariants set out.
pub fn lifecycles(v: &Vocabulary, out: &mut Vec<Entry>) {
    for file in &v.lifecycles.files {
        let entity = format!("lifecycle:{}", file.qname());
        let l = match &file.value {
            Ok(l) => l,
            Err(p) => {
                out.push(unread(&entity, "states", p));
                continue;
            }
        };
        let entry = |c, w: String| Entry::new(&entity, c, &w).at(&l.at.path, l.at.line);
        out.push(entry("states", l.states.join(",")));
        let changes = l.edges.len() + l.past.len() + l.finals.len();
        if changes > 0 {
            let word = format!(
                "edges={} past={} final={}",
                l.edges.len(),
                l.past.len(),
                l.finals.len()
            );
            out.push(entry("changes", word));
        }
        if !l.needs.is_empty() {
            out.push(entry("needs", l.needs.len().to_string()));
        }
        if !l.invariants.is_empty() {
            out.push(entry("invariants", l.invariants.len().to_string()));
        }
    }
}
