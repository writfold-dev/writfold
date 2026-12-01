//! The places of a relationship (its type, the kind at each end), and
//! the state word of an asset or a relationship against the lifecycle its
//! kind or relation names. Same shape as [`super::places`]: two
//! `search` words per place, the kernel decides. Tested IO.
use super::places::{Owner, Place, dir, end_kind, names, owner};
use super::{Decl, LIFECYCLES, RELATIONS, Relation, Vocabulary, Words};
use crate::index::query::Rec;
use crate::write::record::LINK_TYPES;
use rusqlite::Connection;
use writfold_core::account::search;
use writfold_core::guard::Fact;
use writfold_core::vocab::{Fit, placed};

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
    pub fn of(v: &'a Vocabulary, named: Option<&str>) -> Self {
        match named.map(|n| owner(&v.lifecycles, n)) {
            None => Table::Builtin,
            Some(Owner::Read(l)) => Table::Declared(l),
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
        false => search(g.whole(), g.get(ty).is_some()),
    };
    let fit = placed(declared, listed);
    let known = names(g, |r| &r.name);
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
    conn: &Connection,
    rel: &Owner<'_, Relation>,
    (which, id): (&'static str, &str),
) -> Place {
    let (declared, words, at): (Fact, Option<&Words>, Decl) = match rel {
        Owner::Read(r) => {
            let words = if which == "from" { &r.from } else { &r.to };
            (search(true, words.is_some()), words.as_ref(), r.at.clone())
        }
        Owner::Unread => (search(false, false), None, dir(RELATIONS)),
        Owner::Absent => (search(true, false), None, dir(RELATIONS)),
    };
    let at = at_line(at, words);
    let found = end_kind(conn, id);
    let listed = match (&found, words) {
        (Ok(kind), Some(w)) => search(true, w.words.contains(kind)),
        _ => Fact::Unknown,
    };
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

fn at_line(mut at: Decl, words: Option<&Words>) -> Decl {
    if let Some(w) = words {
        at.line = w.line;
    }
    at
}

/// Every place of a relationship: its type, both ends and its state.
pub fn relationship(v: &Vocabulary, conn: &Connection, rec: &Rec) -> Vec<Place> {
    let (Some(ty), Some(from), Some(to)) = (rec.field("type"), rec.field("from"), rec.field("to"))
    else {
        return Vec::new();
    };
    let rel = owner(&v.relations, &ty);
    let mut out = vec![type_place(v, &ty)];
    out.push(end_place(conn, &rel, ("from", &from)));
    out.push(end_place(conn, &rel, ("to", &to)));
    let named = match &rel {
        Owner::Read(r) => r.lifecycle.as_deref(),
        _ => None,
    };
    let table = match (&rel, named) {
        (Owner::Unread, _) => Table::Unread,
        _ => Table::of(v, named),
    };
    out.extend(state(rec, &table));
    out
}
