//! The places of a relationship (its type, the kind at each end), and
//! the state word of an asset or a relationship against the lifecycle its
//! kind or relation names. Same shape as [`super::places`]: two
//! `search` words per place, the kernel decides. Tested IO.
use super::LINK_TYPES;
use super::names::Found;
use super::places::{Hit, Owner, Place, Word, dir, end_kind, names, owner, word};
use super::{Decl, LIFECYCLES, RELATIONS, Relation, Vocabulary, Words};
use crate::index::query::Rec;
use rusqlite::Connection;
use writfold_core::account::search;
use writfold_core::guard::Fact;
use writfold_core::vocab::{Fit, paired, placed};

/// The list a state word is judged against.
pub enum Table<'a> {
    /// A lifecycle that read.
    Declared(&'a super::Lifecycle),
    /// The kind or relation names a lifecycle, or is itself declared in a
    /// file that did not read.
    Unread,
    /// No lifecycle named: the built-in list stays the judge.
    Builtin,
}

impl<'a> Table<'a> {
    /// The lifecycle `named`, written in namespace `from`.
    pub fn of(v: &'a Vocabulary, from: &str, named: Option<&str>) -> Self {
        match named.map(|n| owner(&v.lifecycles, from, n)) {
            None => Table::Builtin,
            Some(Owner::Read(hit)) => Table::Declared(hit.decl),
            Some(_) => Table::Unread,
        }
    }
}

/// The state word's place, when a declared lifecycle (or one that did
/// not read) is its judge; the built-in list is not a place of law V.
pub fn state(rec: &Rec, table: &Table<'_>) -> Option<Place> {
    let word = rec.status.clone()?;
    let (fit, why, at) = match table {
        Table::Builtin => return None,
        Table::Unread => {
            let why = format!("state {word:?} cannot be told: its lifecycle did not read");
            (placed(Fact::Met, Fact::Unknown), why, dir(LIFECYCLES))
        }
        Table::Declared(l) => {
            let fit = placed(Fact::Met, search(true, l.states.contains(&word)));
            let why = format!(
                "state {word:?} is not a state of lifecycle {} ({})",
                l.name,
                l.states.join(", ")
            );
            (fit, why, l.at.clone())
        }
    };
    Some(Place {
        name: "state",
        word,
        fit,
        why,
        at,
    })
}

fn type_place(v: &Vocabulary, ty: &str) -> Place {
    let g = &v.relations;
    let declared = search(g.whole(), g.found());
    let listed = match LINK_TYPES.contains(&ty) {
        true => Fact::Met,
        false if matches!(g.find("", ty), Found::Many(_)) => Fact::Unknown,
        false => search(g.whole(), g.get(ty).is_some()),
    };
    let fit = placed(declared, listed);
    let known = names(g);
    let why = match fit {
        Fit::Misfit => {
            format!("type {ty:?} is not declared ({known}; the built-in types are always listed)")
        }
        _ => format!("type {ty:?} cannot be told: a relation definition did not read"),
    };
    Place {
        name: "type",
        word: ty.to_owned(),
        fit,
        why,
        at: dir(RELATIONS),
    }
}

fn end_place(
    (v, conn): (&Vocabulary, &Connection),
    rel: &Owner<'_, Relation>,
    (which, id): (&'static str, &str),
) -> Place {
    let (declared, words, at, ns): (Fact, Option<&Words>, Decl, &str) = match rel {
        Owner::Read(r) => {
            let words = if which == "from" { &r.from } else { &r.to };
            let said = search(true, words.is_some());
            (said, words.as_ref(), r.at.clone(), r.ns)
        }
        Owner::Unread => (search(false, false), None, dir(RELATIONS), ""),
        Owner::Absent => (search(true, false), None, dir(RELATIONS), ""),
    };
    let at = at_line(at, words);
    let (found, listed) = end_of((v, conn), ns, words, id);
    let fit = placed(declared, listed);
    let list = words.map(|w| w.words.join(", ")).unwrap_or_default();
    let (why, at) = match (&found, words) {
        (_, None) if fit == Fit::Untyped => (
            format!("{which} {id} cannot be told: its relation did not read"),
            at,
        ),
        (Err(reason), _) => (
            format!("{which} {id} {reason}, so its kind cannot be told"),
            at.clone(),
        ),
        (Ok(kind), _) => (
            format!("{which} {id} is a {kind}; the relation takes {which} = {list}"),
            at.clone(),
        ),
    };
    Place {
        name: which,
        word: id.to_owned(),
        fit,
        why,
        at,
    }
}

/// The one place of both ends of a relation with `pairs` (#941): the
/// kernel's `paired` over each pair's two facts. An end with no kind is not
/// told, unless the other fits no pair.
fn ends_place(
    (v, conn): (&Vocabulary, &Connection),
    (r, ty): (&Hit<'_, Relation>, &str),
    (from, to): (&str, &str),
) -> Option<Place> {
    let pairs = r.pairs.as_ref()?;
    let (left, right) = (end_kind(conn, from), end_kind(conn, to));
    let side = |found: &Result<String, &str>, listed: &String| match found {
        Ok(kind) => listed_end(v, r.ns, std::slice::from_ref(listed), kind),
        Err(_) => Fact::Unknown,
    };
    let facts: Vec<(Fact, Fact)> = (pairs.list.iter())
        .map(|(a, b)| (side(&left, a), side(&right, b)))
        .collect();
    let fit = placed(Fact::Met, paired(&facts));
    let shown: Vec<String> = (pairs.list.iter())
        .map(|(a, b)| format!("{a} -> {b}"))
        .collect();
    let said = |id: &str, found: &Result<String, &str>| match found {
        Ok(kind) => format!("{id} is a {kind}"),
        Err(reason) => format!("{id} {reason}"),
    };
    let word = format!("{from} -> {to}");
    let found = match (&left, &right) {
        (Ok(a), Ok(b)) => format!("is {a} -> {b}"),
        _ => {
            let how = match fit {
                Fit::Misfit => "fits no pair",
                _ => "cannot be told",
            };
            format!("{how}: {}, {}", said(from, &left), said(to, &right))
        }
    };
    let why = format!("{ty} takes {}, and {word} {found}", shown.join(" or "));
    let mut at = r.at.clone();
    at.line = pairs.line;
    Some(Place {
        name: "ends",
        word,
        fit,
        why,
        at,
    })
}

/// The kind of the asset `text` names, and whether `words` lists it: the
/// one reading of a relationship's end and of a `ref` field's value (#940).
pub(super) fn end_of(
    (v, conn): (&Vocabulary, &Connection),
    ns: &str,
    words: Option<&Words>,
    text: &str,
) -> (Result<String, &'static str>, Fact) {
    let found = end_kind(conn, text);
    let listed = match (&found, words) {
        (Ok(kind), Some(w)) => listed_end(v, ns, &w.words, kind),
        _ => Fact::Unknown,
    };
    (found, listed)
}

/// Whether an end's kind, or a kind above it, is one the relation lists
/// (law V over `is_a`). A word that names no declared kind lists nothing;
/// an ambiguous one may list it, so "no" is then not told.
pub(super) fn listed_end(v: &Vocabulary, ns: &str, words: &[String], kind: &str) -> Fact {
    // A kind no file declares lists by its own name; "no" needs every kind
    // file read (law U, `Calculus.Instance.listed_end_no_needs_whole`, #384).
    let by_name = || {
        let whole = v.kinds.whole();
        // With kinds unread, a short word of a namespace means its name
        // only where the namespace is known to hold no such kind.
        let same = |w: &String| {
            let root = whole || ns.is_empty() || w.contains('/');
            w == kind && (root || v.kinds.find(ns, w) == Found::Missing)
        };
        search(whole, words.iter().any(same))
    };
    let at = match v.kinds.find("", kind) {
        Found::One(at) => at,
        Found::Missing | Found::Unlisted => return by_name(),
        Found::Many(_) => return Fact::Unknown,
    };
    let mut flags = vec![false; v.kinds.files.len()];
    let mut unsure = false;
    for word in words {
        match v.kinds.find(ns, word) {
            Found::One(i) => {
                if let Some(flag) = flags.get_mut(i) {
                    *flag = true;
                }
            }
            Found::Many(_) | Found::Unlisted => unsure = true,
            Found::Missing => {}
        }
    }
    match (v.is_a_graph(&flags, at), unsure) {
        (Fact::Unmet, true) => Fact::Unknown,
        (fact, _) => fact,
    }
}

fn at_line(mut at: Decl, words: Option<&Words>) -> Decl {
    if let Some(w) = words {
        at.line = w.line;
    }
    at
}

/// A `type`, `from` or `to` that is not text: it is kept as written, never
/// coerced, and its place cannot be told (the amendment's rule 2, #383), so
/// the record is untyped, never free.
fn invalid(which: &'static str) -> Place {
    Place {
        name: which,
        word: String::new(),
        fit: placed(Fact::Unknown, Fact::Unknown),
        why: format!("{which} is not text, so the relationship cannot be told"),
        at: dir(RELATIONS),
    }
}

/// Every place of a relationship: its type, both ends and its state.
pub fn relationship(v: &Vocabulary, conn: &Connection, rec: &Rec) -> Vec<Place> {
    let words = [
        ("type", word(rec, "type")),
        ("from", word(rec, "from")),
        ("to", word(rec, "to")),
    ];
    let bad: Vec<Place> = (words.iter())
        .filter(|(_, w)| *w != Word::Absent && !matches!(w, Word::Text(_)))
        .map(|(which, _)| invalid(which))
        .collect();
    if !bad.is_empty() {
        return bad;
    }
    let [
        (_, Word::Text(ty)),
        (_, Word::Text(from)),
        (_, Word::Text(to)),
    ] = words
    else {
        return Vec::new();
    };
    let rel = owner(&v.relations, "", &ty);
    let mut out = vec![type_place(v, &ty)];
    match &rel {
        Owner::Read(r) if r.pairs.is_some() => {
            out.extend(ends_place((v, conn), (r, &ty), (&from, &to)));
        }
        _ => {
            out.push(end_place((v, conn), &rel, ("from", &from)));
            out.push(end_place((v, conn), &rel, ("to", &to)));
        }
    }
    let table = match &rel {
        Owner::Unread => Table::Unread,
        Owner::Read(r) => Table::of(v, r.ns, r.lifecycle.as_deref()),
        Owner::Absent => Table::Builtin,
    };
    out.extend(state(rec, &table));
    out
}
