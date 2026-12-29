//! A record's places, each handed to law V as two `search` words
//! (`writfold_core::account::search`): was the place declared, and is the
//! word listed. "None" needs the directory read whole: a file that did
//! not read never frees a place and never makes a misfit. The kernel
//! ([`writfold_core::vocab`]) decides; this finds the words (tested IO).
use super::counted;
use super::names::Found;
use super::places_rel::{Table, state};
use super::snapshot::Snapshot;
use super::{Decl, Group, KINDS, Parsed, Vocabulary};
use crate::index::query::Rec;
use crate::vocab::chain::Taken;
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

/// The asset a written end names, as [`super::link_end::resolve`] reads it
/// for the count (law R, `Calculus.Instance.KB.endKindOf`, #379), or why
/// there is none.
pub fn end_asset(conn: &Connection, text: &str) -> Result<Rec, &'static str> {
    let id = match super::link_end::resolve(conn, text) {
        Ok(super::link_end::From::One(id)) => id,
        Ok(super::link_end::From::Ambiguous(_)) => return Err("is another name of two records"),
        Ok(super::link_end::From::Untold) => {
            return Err("cannot be told: a record file did not read");
        }
        Ok(super::link_end::From::Missing(_)) | Err(_) => return Err("is not an asset in this KB"),
    };
    match crate::index::query::record(conn, &id) {
        Ok(Some(rec)) if rec.kind == "asset" => Ok(rec),
        _ => Err("is not an asset in this KB"),
    }
}

/// The kind of the asset a written end names, or why it cannot be told.
pub fn end_kind(conn: &Connection, text: &str) -> Result<String, &'static str> {
    match kind_word(&end_asset(conn, text)?) {
        Word::Text(kind) => Ok(kind),
        Word::Absent => Err("has no kind"),
        Word::Invalid => Err("has a kind that is not text"),
    }
}

/// A record's word for a key, as written (the amendment's rule 2, #383):
/// text, absent (or blank), or present and not text, which is never
/// coerced to text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Word {
    Text(String),
    Absent,
    Invalid,
}

impl Word {
    /// The text, when the word is text.
    pub fn text(self) -> Option<String> {
        match self {
            Word::Text(t) => Some(t),
            Word::Absent | Word::Invalid => None,
        }
    }
}

/// The word a record's raw JSON holds for `key`.
pub fn word(rec: &Rec, key: &str) -> Word {
    let Ok(raw) = serde_json::from_str::<serde_json::Value>(&rec.extra) else {
        return Word::Absent;
    };
    match raw.get(key) {
        None => Word::Absent,
        Some(serde_json::Value::String(s)) if s.trim().is_empty() => Word::Absent,
        Some(serde_json::Value::String(s)) => Word::Text(s.trim().to_owned()),
        Some(_) => Word::Invalid,
    }
}

/// An asset's `kind` word.
pub fn kind_word(rec: &Rec) -> Word {
    word(rec, "kind")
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
        Found::Many(_) | Found::Unlisted => Owner::Unread,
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

fn kind_place(v: &Vocabulary, written: &Word) -> Place {
    let text = written.clone().text();
    let word = text.as_deref();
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
        (_, _) if *written == Word::Invalid => {
            let why = "the asset's kind is not text, so its kind cannot be told".to_owned();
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
fn asset((v, conn): (&Vocabulary, &Connection), rec: &Rec) -> Vec<Place> {
    let written = kind_word(rec);
    let mut out = vec![kind_place(v, &written)];
    let word = written.text();
    let owner = word.as_deref().map(|w| owner(&v.kinds, "", w));
    let table = match &owner {
        Some(Owner::Read(hit)) => {
            out.extend(super::places_kind::of((v, conn), rec, hit.index));
            match v.lifecycle_of(hit.index) {
                Taken::Named(name, ns) => Table::of(v, ns, Some(name)),
                Taken::Nowhere => Table::Builtin,
                Taken::Untold => Table::Unread,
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

/// [`judge`], and with the snapshot (`snap`) the counted relations too
/// (#284, #357). Only admission passes `None`: an excess is its witness.
pub fn judge_with(v: &Vocabulary, conn: &Connection, rec: &Rec, snap: Option<&Snapshot>) -> Judged {
    let places = match rec.kind.as_str() {
        "asset" => {
            let mut places = asset((v, conn), rec);
            places.extend(snap.map(|s| counted::places(v, rec, s)).unwrap_or_default());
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
    let list = super::row::vocabulary(&rec.kind);
    let Some(word) = &rec.status else {
        return false;
    };
    let listed = search(true, list.contains(&word.as_str()));
    placed(search(true, !list.is_empty()), listed) == Fit::Misfit
}
