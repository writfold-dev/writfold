//! A record's places, each handed to law V as two `search` words
//! (`writfold_core::account::search`): was the place declared, and is the
//! word listed. "None" needs the directory read whole: a file that did
//! not read never frees a place and never makes a misfit. The kernel
//! ([`writfold_core::vocab`]) decides; this finds the words (tested IO).
use super::counted::{self, Ends};
use super::names::Found;
use super::places_rel::{Table, state};
use super::{Decl, Group, KINDS, Parsed, Vocabulary};
use crate::index::query::Rec;
use rusqlite::Connection;
use writfold_core::account::search;
use writfold_core::guard::Fact;
use writfold_core::vocab::{Fit, all, placed};

/// One word in one place, and what the vocabulary says of it.
#[derive(Clone, Debug)]
pub struct Place {
    /// `kind`, `type`, `from`, `to`, `state` or `required`.
    pub name: &'static str,
    pub word: String,
    pub fit: Fit,
    /// Why, in a line.
    pub why: String,
    /// The declaration spoken of: its file or directory, and its line.
    pub at: Decl,
}

/// A record's places and what they add up to.
#[derive(Clone, Debug)]
pub struct Judged {
    pub fit: Fit,
    pub places: Vec<Place>,
    /// The state word is outside its list: `vocab=unknown`.
    pub unknown: bool,
}

/// The lookup of an end's kind in the index: the kind, or why it cannot
/// be told.
pub fn end_kind(conn: &Connection, id: &str) -> Result<String, &'static str> {
    let found = match crate::index::query::record(conn, id) {
        Ok(Some(rec)) if rec.kind == "asset" => rec,
        _ => return Err("is not an asset in this KB"),
    };
    found.field("kind").ok_or("has no kind")
}

/// A declaration found: the declaration, the namespace of its file and
/// the text it was read from, and its position among the files.
pub struct Hit<'a, T> {
    pub decl: &'a T,
    pub ns: &'a str,
    pub text: &'a str,
    pub index: usize,
}

impl<T> std::ops::Deref for Hit<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.decl
    }
}

/// What reading the declaration of a name found.
pub enum Owner<'a, T> {
    Read(Hit<'a, T>),
    /// A file of that name did not read, the directory was not listed, or
    /// the name is ambiguous.
    Unread,
    /// The directory was read whole and holds no such file.
    Absent,
}

/// The declaration `name` finds when written in namespace `from` (a
/// record writes from the root).
pub fn owner<'a, T>(group: &'a Group<T>, from: &str, name: &str) -> Owner<'a, T> {
    match group.find(from, name) {
        Found::One(index) => {
            let Some(file) = group.files.get(index) else {
                return Owner::Unread;
            };
            match &file.value {
                Ok(decl) => Owner::Read(Hit {
                    decl,
                    ns: &file.ns,
                    text: &file.text,
                    index,
                }),
                Err(_) => Owner::Unread,
            }
        }
        Found::Many(_) => Owner::Unread,
        Found::Missing if group.unlisted.is_some() => Owner::Unread,
        Found::Missing => Owner::Absent,
    }
}

pub(super) fn dir(path: &str) -> Decl {
    Decl {
        path: path.to_owned(),
        line: 0,
    }
}

/// The qualified names that read, as `a, b, c`.
pub(super) fn names<T>(group: &Group<T>) -> String {
    let mut all: Vec<String> = (group.files.iter())
        .filter(|f| f.value.is_ok())
        .map(Parsed::qname)
        .collect();
    all.sort_unstable();
    all.join(", ")
}

fn kind_place(v: &Vocabulary, word: Option<&str>) -> Place {
    let g = &v.kinds;
    let declared = search(g.whole(), g.found());
    let listed = match word {
        Some(w) if matches!(g.find("", w), Found::Many(_)) => Fact::Unknown,
        Some(w) => search(g.whole(), g.get(w).is_some()),
        None => Fact::Unknown,
    };
    let fit = placed(declared, listed);
    let shown = word.unwrap_or("").to_owned();
    let (why, at) = match (fit, word.and_then(|w| g.get(w))) {
        (Fit::Fits, Some(k)) => (format!("kind {shown:?} is declared"), k.at.clone()),
        (Fit::Misfit, _) => {
            let known = names(g);
            let why = format!("kind {shown:?} is not declared ({known})");
            (why, dir(KINDS))
        }
        (_, _) if word.is_none() => {
            let why = "the asset has no kind, so its kind cannot be told".to_owned();
            (why, dir(KINDS))
        }
        (_, _) => {
            let why = format!("kind {shown:?} cannot be told: a kind definition did not read");
            (why, dir(KINDS))
        }
    };
    Place {
        name: "kind",
        word: shown,
        fit,
        why,
        at,
    }
}

/// Every place of an asset.
fn asset(v: &Vocabulary, rec: &Rec) -> Vec<Place> {
    let word = rec.field("kind");
    let mut out = vec![kind_place(v, word.as_deref())];
    let owner = word.as_deref().map(|w| owner(&v.kinds, "", w));
    let table = match &owner {
        Some(Owner::Read(hit)) => {
            out.extend(super::places_kind::of(v, rec, hit.index));
            match v.lifecycle_of(hit.index) {
                Some((name, ns)) => Table::of(v, ns, Some(name)),
                None => Table::Builtin,
            }
        }
        Some(Owner::Unread) => Table::Unread,
        _ => Table::Builtin,
    };
    out.extend(state(rec, &table));
    out
}

/// The judgment of an asset or a relationship against a vocabulary; any
/// other record kind is free. A record whose places are all free is free.
pub fn judge(v: &Vocabulary, conn: &Connection, rec: &Rec) -> Judged {
    judge_with(v, conn, rec, None)
}

/// [`judge`], and with the relationship records of the asset (`ends`) the
/// counted relations too (#284). Reads that must stay cheap pass `None`.
pub fn judge_with(v: &Vocabulary, conn: &Connection, rec: &Rec, ends: Option<&Ends>) -> Judged {
    let places = match rec.kind.as_str() {
        "asset" => {
            let mut places = asset(v, rec);
            places.extend(ends.map(|e| counted::places(v, rec, e)).unwrap_or_default());
            places
        }
        "relationship" => super::places_rel::relationship(v, conn, rec),
        _ => Vec::new(),
    };
    let fits: Vec<Fit> = places.iter().map(|p| p.fit).collect();
    let judged = places.iter().find(|p| p.name == "state");
    let unknown = match judged {
        Some(state) => state.fit == Fit::Misfit,
        None => builtin_unknown(rec),
    };
    Judged {
        fit: all(&fits),
        places,
        unknown,
    }
}

/// Whether a state word is outside the list the built-in vocabulary has
/// for its record kind, as `vocab=unknown` has always meant: judged by
/// the kernel with the built-in list as the declaration.
pub fn builtin_unknown(rec: &Rec) -> bool {
    let list = crate::verbs::vocabulary(&rec.kind);
    let Some(word) = &rec.status else {
        return false;
    };
    let listed = search(true, list.contains(&word.as_str()));
    placed(search(true, !list.is_empty()), listed) == Fit::Misfit
}
