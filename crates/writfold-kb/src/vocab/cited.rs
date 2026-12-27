//! Where a vocabulary reference points now (#306): the declaration (or
//! the part of one) a [`VRef`] resolves to in the vocabulary read, and the
//! digest of it in the normal form ([`super::normal`]). `cite make` writes
//! that digest as `def=`; `kb stale` compares it and hands the facts to
//! `writfold_core::verdict::declared`; `kb lint --records` and `uses`
//! read the same answer. The resolution of a name is [`super::names`]
//! (law R); nothing is decided here. Tested IO.
use super::load::{Group, Vocabulary};
use super::names::{Found, near};
use super::normal::{def, document};
use super::parts::{listing, part_value};
use super::vref::{Part, Sort, VRef};
use serde_json::Value;

/// What a reference resolved to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Located {
    /// One declaration, or one part of it, and its digest now.
    One { name: String, def: String },
    /// The one declaration's file did not read: no digest can be taken.
    Unread { name: String },
    /// Two or more at the deciding step: never a choice.
    Many(Vec<String>),
    /// Nothing answers to it.
    Missing(Gone),
}

/// What is known of a reference that resolved to nothing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Gone {
    /// The sort's directory was listed in full and every file read (for a
    /// part: its declaration read). Only then is "none" a fact.
    pub whole: bool,
    /// Declared names near the one written, as `qname`s.
    pub near: Vec<String>,
    /// For a missing part of a declaration that read: the parts it has.
    pub has: Option<Vec<String>>,
    /// Exactly one other declaration of the sort has the cited body.
    pub elsewhere: Option<String>,
}

/// The reading of one reference against one vocabulary.
pub struct Lookup<'a> {
    vocab: Option<&'a Vocabulary>,
    doc: std::cell::OnceCell<Value>,
}

impl<'a> Lookup<'a> {
    pub fn new(vocab: Option<&'a Vocabulary>) -> Self {
        Self {
            vocab,
            doc: std::cell::OnceCell::new(),
        }
    }

    /// The normal form of the vocabulary read (`null` when none is declared).
    pub fn document(&self) -> &Value {
        self.doc
            .get_or_init(|| self.vocab.map_or(Value::Null, document))
    }

    /// Where `r` points now. `cited` is the digest the citation holds,
    /// used only to find the same body under another name.
    pub fn locate(&self, r: &VRef, cited: Option<&str>) -> Located {
        let Some(v) = self.vocab else {
            return Located::Missing(Gone {
                whole: true,
                near: Vec::new(),
                has: None,
                elsewhere: None,
            });
        };
        let (found, whole, known) = match r.sort {
            Sort::Kind => view(&v.kinds, &r.name),
            Sort::Relation => view(&v.relations, &r.name),
            Sort::Lifecycle => view(&v.lifecycles, &r.name),
        };
        let entries = self.entries(r.sort);
        match found {
            Found::Many(at) => Located::Many(
                at.iter()
                    .filter_map(|i| known.get(*i))
                    .map(|k| k.0.clone())
                    .collect(),
            ),
            Found::One(at) => match known.get(at) {
                Some((name, true)) => self.one(r, name, entries),
                Some((name, false)) => Located::Unread { name: name.clone() },
                None => self.missing(r, &known, whole, cited),
            },
            Found::Unlisted => Located::Unread {
                name: r.name.clone(),
            },
            Found::Missing => {
                let built = builtin(entries, r).map(|e| self.part_of(r, &r.name, e));
                match built {
                    Some(l) if !was_declared(&l, cited) => l,
                    _ => self.missing(r, &known, whole, cited),
                }
            }
        }
    }

    fn entries(&self, sort: Sort) -> &[Value] {
        let key = match sort {
            Sort::Kind => "kinds",
            Sort::Relation => "relations",
            Sort::Lifecycle => "lifecycles",
        };
        self.document()
            .get(key)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
    }

    fn one(&self, r: &VRef, name: &str, entries: &[Value]) -> Located {
        match entries.iter().find(|e| e["name"].as_str() == Some(name)) {
            Some(entry) => self.part_of(r, name, entry),
            None => Located::Unread {
                name: name.to_owned(),
            },
        }
    }

    fn part_of(&self, r: &VRef, name: &str, entry: &Value) -> Located {
        let whole = |digest: Option<&str>| Located::One {
            name: name.to_owned(),
            def: digest.unwrap_or_default().to_owned(),
        };
        let Some(part) = &r.part else {
            return whole(entry["def"].as_str());
        };
        match part_value(entry, part) {
            Some(value) => Located::One {
                name: name.to_owned(),
                def: def(&value),
            },
            None => Located::Missing(Gone {
                whole: true,
                near: Vec::new(),
                has: Some(listing(entry, part)),
                elsewhere: None,
            }),
        }
    }

    fn missing(
        &self,
        r: &VRef,
        known: &[(String, bool)],
        whole: bool,
        cited: Option<&str>,
    ) -> Located {
        let names: Vec<&str> = known.iter().map(|k| k.0.as_str()).collect();
        let elsewhere = match (whole, &r.part, cited) {
            (true, None, Some(cited)) => self.rebodied(r, cited),
            (true, Some(part), Some(cited)) => self.part_elsewhere(r, part, cited),
            _ => None,
        };
        Located::Missing(Gone {
            whole,
            near: near(&r.name, &names)
                .into_iter()
                .map(str::to_owned)
                .collect(),
            has: None,
            elsewhere,
        })
    }

    /// The one declaration of the sort whose body, under the cited name,
    /// has the cited digest.
    fn rebodied(&self, r: &VRef, cited: &str) -> Option<String> {
        let mut same = self.entries(r.sort).iter().filter(|e| {
            e["name"].as_str() != Some(&r.name) && under(e, &r.name).as_deref() == Some(cited)
        });
        let one = same.next()?;
        match same.next() {
            None => one["name"].as_str().map(str::to_owned),
            Some(_) => None,
        }
    }
}

impl Lookup<'_> {
    /// The one other declaration of the sort that has the cited part with
    /// the cited digest (a part's digest does not hold its declaration's
    /// name).
    fn part_elsewhere(&self, r: &VRef, part: &Part, cited: &str) -> Option<String> {
        let mut same = self.entries(r.sort).iter().filter(|e| {
            e["name"].as_str() != Some(&r.name)
                && part_value(e, part).is_some_and(|v| def(&v) == cited)
        });
        let one = same.next()?;
        match same.next() {
            None => one["name"].as_str().map(str::to_owned),
            Some(_) => None,
        }
    }
}

/// A built-in answer that is not what the citation pinned: the pin was
/// taken of a declared relation whose file is gone, and a citation of a
/// declared relation never resolves to a link type (#323).
fn was_declared(built: &Located, cited: Option<&str>) -> bool {
    match (built, cited) {
        (Located::One { def, .. }, Some(c)) => def != c,
        _ => false,
    }
}

/// `(found, whole, [(qname, read)])` of one directory.
fn view<T>(g: &Group<T>, name: &str) -> (Found, bool, Vec<(String, bool)>) {
    let known = g
        .files
        .iter()
        .map(|f| (f.qname(), f.value.is_ok()))
        .collect();
    (g.find("", name), g.whole(), known)
}

/// A relation Writfold itself knows (a link type) with no file.
fn builtin<'a>(entries: &'a [Value], r: &VRef) -> Option<&'a Value> {
    entries.iter().find(|e| {
        r.sort == Sort::Relation
            && e["builtin"].as_bool() == Some(true)
            && e["name"].as_str() == Some(&r.name)
    })
}

/// The entry's digest as if it were written under `name`: the body alone.
fn under(entry: &Value, name: &str) -> Option<String> {
    let mut e = entry.clone();
    let object = e.as_object_mut()?;
    object.remove("def");
    object.remove("at");
    object.insert("name".into(), Value::String(name.to_owned()));
    if object.contains_key("short") {
        let (ns, short) = super::names::split(name);
        object.insert("short".into(), Value::String(short.to_owned()));
        object.insert("namespace".into(), Value::String(ns.to_owned()));
    }
    Some(def(&e))
}
