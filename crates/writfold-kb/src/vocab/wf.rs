//! The declarations that parsed, as the proved well-formedness checker
//! takes them (#336, RFC 2026-12-02-vocabulary-assurance-boundary): every
//! name interned to an index, every reference resolved in the namespace
//! of the file that wrote it. A reference that finds one declaration is
//! its qualified name; one that finds none, or several, is a name of its
//! own that no declaration has, and how it failed is kept for the
//! message. A name whose file did not read is kept as unread: the reader
//! has reported that file, so a fault about the name is not reported
//! again. The decision is `writfold_core::ontology::check`; this module
//! and [`super::wf_render`] are tested IO.
use super::names::Found;
use super::sema::{Ent, Input};
use super::{Allowed, FieldDecl, FieldType, Kind, Lifecycle, Relation, Words};
use std::collections::{BTreeSet, HashMap};
use writfold_core::ontology::{self, Fault};
use writfold_core::vocab::Shape;

/// How a reference that found no single declaration failed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Failed {
    Missing,
    /// The qualified names it found at the step that decided.
    Many(Vec<String>),
}

/// The interned vocabulary and what the renderer needs to say a fault.
pub struct Normal {
    pub vocab: ontology::Vocabulary,
    index: HashMap<String, usize>,
    /// Each index's text: a qualified name, a word, or a reference as written.
    pub text: Vec<String>,
    pub failed: HashMap<usize, Failed>,
    /// Names of declarations whose file did not read.
    pub unread: BTreeSet<usize>,
}

impl Normal {
    fn new((kinds_whole, relations_whole, lifecycles_whole): (bool, bool, bool)) -> Self {
        let vocab = ontology::Vocabulary {
            kinds: Vec::new(),
            relations: Vec::new(),
            lifecycles: Vec::new(),
            kinds_whole,
            relations_whole,
            lifecycles_whole,
        };
        Normal {
            vocab,
            index: HashMap::new(),
            text: Vec::new(),
            failed: HashMap::new(),
            unread: BTreeSet::new(),
        }
    }

    /// The index of a name, interning it on first sight.
    pub fn id(&mut self, key: &str) -> usize {
        if let Some(at) = self.index.get(key) {
            return *at;
        }
        let at = self.text.len();
        self.text.push(key.to_owned());
        self.index.insert(key.to_owned(), at);
        at
    }

    /// The index a name already has, if any.
    pub fn get(&self, key: &str) -> Option<usize> {
        self.index.get(key).copied()
    }

    /// A reference written in namespace `from`, looked up among `known`
    /// (every file's qualified name) of which `read` parsed; `unlisted`
    /// are the namespaces that could not be listed.
    fn resolve(&mut self, (from, name): (&str, &str), (known, read, unlisted): Known<'_>) -> usize {
        let names = known.iter().map(String::as_str);
        let found = super::names::find(names, unlisted, (from, name));
        match found {
            Found::One(at) => {
                let qname = known.get(at).map_or(name, String::as_str).to_owned();
                let id = self.id(&qname);
                if !read.contains(&qname) {
                    self.unread.insert(id);
                }
                id
            }
            Found::Missing => self.failed_ref((from, name), Failed::Missing),
            // Not known either way: kept as a declaration that did not read.
            Found::Unlisted => {
                let id = self.failed_ref((from, name), Failed::Missing);
                self.unread.insert(id);
                id
            }
            Found::Many(at) => {
                let all = at.iter().filter_map(|i| known.get(*i).cloned()).collect();
                self.failed_ref((from, name), Failed::Many(all))
            }
        }
    }

    /// The id of a reference written in `from` that resolved to no single
    /// declaration.
    pub(super) fn failed_id(&self, (from, name): (&str, &str)) -> Option<usize> {
        self.get(&format!("\u{0}{from}\u{0}{name}"))
    }

    /// A name of its own for a reference that resolved to no single
    /// declaration: no qualified name holds a NUL, so it is no declaration's.
    fn failed_ref(&mut self, (from, name): (&str, &str), how: Failed) -> usize {
        let id = self.id(&format!("\u{0}{from}\u{0}{name}"));
        self.failed.insert(id, how);
        id
    }
}

/// The names of the parsed declarations of one kind of file.
fn read_names<T>(ents: &[Ent<'_, T>]) -> Vec<String> {
    ents.iter().map(|e| e.qname.clone()).collect()
}

fn shape(f: &FieldDecl) -> Shape {
    match f.element() {
        FieldType::String if f.allowed.is_some() => Shape::OneOf,
        FieldType::String | FieldType::Ref | FieldType::List => Shape::Text,
        FieldType::Integer => Shape::Int(
            f.minimum.as_ref().map(|n| n.value),
            f.maximum.as_ref().map(|n| n.value),
        ),
        FieldType::Boolean => Shape::Bool,
    }
}

fn field(n: &mut Normal, f: &FieldDecl) -> ontology::Field {
    let word = |a: &Allowed| match a {
        Allowed::Text(t) => t.clone(),
        Allowed::Int(i) => i.to_string(),
    };
    let words = (f.allowed.iter().flatten())
        .map(|a| n.id(&word(&a.value)))
        .collect();
    ontology::Field {
        key: n.id(&f.key.value),
        shape: shape(f),
        words,
    }
}

/// The interned vocabulary of `input`; `(kinds, relations, lifecycles)` whole flags (#1660).
pub fn normal(input: &Input<'_>, whole: (bool, bool, bool)) -> Normal {
    let mut n = Normal::new(whole);
    let kinds = (
        &input.names.kinds[..],
        &read_names(&input.kinds)[..],
        &input.names.unlisted_kinds[..],
    );
    let lives = (
        &input.names.lifecycles[..],
        &read_names(&input.lifecycles)[..],
        &input.names.unlisted_lifecycles[..],
    );
    for e in &input.kinds {
        n.id(&e.qname);
    }
    for e in &input.relations {
        n.id(&e.qname);
    }
    for e in &input.lifecycles {
        n.id(&e.qname);
    }
    for e in &input.kinds {
        let k = kind(&mut n, e, (kinds, lives));
        n.vocab.kinds.push(k);
    }
    for e in &input.relations {
        let r = relation(&mut n, e, (kinds, lives));
        n.vocab.relations.push(r);
    }
    for e in &input.lifecycles {
        let l = lifecycle(&mut n, e);
        n.vocab.lifecycles.push(l);
    }
    n
}

/// Every file's qualified name, those that parsed, and the namespaces that
/// could not be listed.
type Known<'k> = (&'k [String], &'k [String], &'k [String]);

fn kind(
    n: &mut Normal,
    e: &Ent<'_, Kind>,
    (kinds, lives): (Known<'_>, Known<'_>),
) -> ontology::Kind {
    let k: &Kind = e.decl;
    let parent = (k.is_a.as_ref()).map(|p| n.resolve((e.ns(), &p.value), kinds));
    let lifecycle = (k.lifecycle.as_ref()).map(|l| n.resolve((e.ns(), l), lives));
    let fields = k.fields.iter().map(|f| field(n, f)).collect();
    ontology::Kind {
        name: n.id(&e.qname),
        parent,
        lifecycle,
        fields,
    }
}

fn ends(n: &mut Normal, ns: &str, side: Option<&Words>, kinds: Known<'_>) -> Option<Vec<usize>> {
    let words = &side?.words;
    Some(words.iter().map(|w| n.resolve((ns, w), kinds)).collect())
}

fn relation(
    n: &mut Normal,
    e: &Ent<'_, Relation>,
    (kinds, lives): (Known<'_>, Known<'_>),
) -> ontology::Relation {
    let r = e.decl;
    let lifecycle = (r.lifecycle.as_ref()).map(|l| n.resolve((e.ns(), l), lives));
    // The sides of `pairs` hold each word once; two words may still be one
    // kind, which is no fault here.
    let mut side = |words: Option<&Words>| {
        let mut ids = ends(n, e.ns(), words, kinds)?;
        if r.pairs.is_some() {
            let mut seen = std::collections::BTreeSet::new();
            ids.retain(|id| seen.insert(*id));
        }
        Some(ids)
    };
    let (src, dst) = (side(r.left()), side(r.right()));
    ontology::Relation {
        name: n.id(&e.qname),
        src,
        dst,
        lifecycle,
    }
}

fn edges(n: &mut Normal, list: &[(String, String)]) -> Vec<(usize, usize)> {
    list.iter().map(|(a, b)| (n.id(a), n.id(b))).collect()
}

fn lifecycle(n: &mut Normal, e: &Ent<'_, Lifecycle>) -> ontology::Lifecycle {
    let l = e.decl;
    let needs: Vec<(String, String)> = l.needs.iter().map(|x| x.edge.clone()).collect();
    ontology::Lifecycle {
        name: n.id(&e.qname),
        states: l.states.iter().map(|s| n.id(s)).collect(),
        edges: edges(n, &l.edges),
        past: edges(n, &l.past),
        finals: l.finals.iter().map(|s| n.id(s)).collect(),
        needs: edges(n, &needs),
    }
}

/// What the proved checker says of `input`: its faults, each once.
pub fn faults(n: &Normal) -> Vec<Fault> {
    let mut out = ontology::check(&n.vocab);
    out.sort_unstable();
    out.dedup();
    out
}
