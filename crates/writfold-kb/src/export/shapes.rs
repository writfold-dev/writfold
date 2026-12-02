//! `kb export --shapes`, the kinds (#330): each kind that reads, whose
//! `is_a` chain reads to a root and whose lifecycle reads, as an
//! `rdfs:Class` that is also a `sh:NodeShape` (an implicit class target,
//! which takes the instances of a subclass); `is_a` as `rdfs:subClassOf`;
//! each `required` key, `[field.<key>]` table and lifecycle as a property
//! shape on the kind that declares it, so a subkind is held to its
//! ancestors' shapes through its class. Anything else is an entry left
//! over, never a shape guessed. Tested IO.
use super::names::{Names, a, rdfs, sh};
use super::nt::{Graph, Term, blank, int, text};
use super::profile::Entry;
use crate::defs::Problem;
use crate::vocab::names::Found;
use crate::vocab::places_rel::Table;
use crate::vocab::{Allowed, FieldDecl, FieldType, Group, Kind, Parsed, Vocabulary};

/// Which declarations were carried, by position in their directory.
#[derive(Default)]
pub struct Kept {
    pub kinds: Vec<bool>,
    pub relations: Vec<bool>,
}

/// The kinds, relations and lifecycles: their triples into `g` and an
/// entry for each construct met into `out`.
pub fn project(v: &Vocabulary, (n, g): (&Names, &mut Graph), out: &mut Vec<Entry>) -> Kept {
    let mut kinds = Vec::with_capacity(v.kinds.files.len());
    for at in 0..v.kinds.files.len() {
        kinds.push(kind(v, (n, &mut *g), at, out));
    }
    let relations = super::shapes_rel::relations(v, (n, g), &kinds, out);
    super::shapes_rel::lifecycles(v, out);
    for (dir, problem) in [
        (v.kinds.dir, &v.kinds.unlisted),
        (v.relations.dir, &v.relations.unlisted),
        (v.lifecycles.dir, &v.lifecycles.unlisted),
    ] {
        if let Some(p) = problem {
            out.push(unread(&format!("directory:{dir}"), "kind", p));
        }
    }
    Kept { kinds, relations }
}

/// The entry of a declaration that did not read.
pub fn unread(entity: &str, construct: &'static str, p: &Problem) -> Entry {
    let first = p.report.diagnostics.iter().find(|d| d.is_error());
    let code = first.map_or("file.unreadable", |d| d.code);
    Entry::new(entity, construct, "")
        .at(&p.path, 0)
        .left(format!("did not read ({code})"))
}

/// `name` written in namespace `from`, qualified, when it finds exactly
/// one declaration and that one read.
pub fn resolved<T>(group: &Group<T>, from: &str, name: &str) -> Option<(usize, String)> {
    match group.find(from, name) {
        Found::One(at) => {
            let file = group.files.get(at)?;
            file.value.is_ok().then(|| (at, file.qname()))
        }
        _ => None,
    }
}

/// Why kind `at` cannot be carried, if it cannot.
fn blocked(v: &Vocabulary, at: usize, (file, k): (&Parsed<Kind>, &Kind)) -> Option<String> {
    let (chain, whole) = v.chain(at);
    if !whole {
        return Some("its `is_a` chain does not read to a root".into());
    }
    let own = k.lifecycle.as_deref()?;
    let Some((_, mine)) = resolved(&v.lifecycles, &file.ns, own) else {
        return Some(format!(
            "its lifecycle {own} does not read or is not declared"
        ));
    };
    let above = chain.get(1).and_then(|parent| v.lifecycle_of(*parent));
    match above.and_then(|(name, ns)| resolved(&v.lifecycles, ns, name)) {
        Some((_, theirs)) if theirs != mine => Some(format!(
            "it names lifecycle {mine} over its parent's {theirs}, and SHACL conjoins a parent's shapes"
        )),
        _ => None,
    }
}

/// One property shape of `owner`, labelled from `seed`.
pub fn property(g: &mut Graph, owner: &Term, seed: &str, parts: &[(Term, Term)]) {
    let node = blank(seed);
    g.add(owner, &sh("property"), &node);
    for (p, o) in parts {
        g.add(&node, p, o);
    }
}

fn kind(v: &Vocabulary, (n, g): (&Names, &mut Graph), at: usize, out: &mut Vec<Entry>) -> bool {
    let Some(file) = v.kinds.files.get(at) else {
        return false;
    };
    let (q, entity) = (file.qname(), format!("kind:{}", file.qname()));
    let k = match &file.value {
        Ok(k) => k,
        Err(p) => {
            out.push(unread(&entity, "kind", p));
            return false;
        }
    };
    let entry = |c, w: &str| Entry::new(&entity, c, w).at(&k.at.path, k.at.line);
    if let Some(why) = blocked(v, at, (file, k)) {
        out.push(entry("kind", &q).left(why));
        return false;
    }
    let me = n.kind(&q);
    g.add(&me, &a(), &rdfs("Class"));
    g.add(&me, &a(), &sh("NodeShape"));
    out.push(entry("kind", &q));
    if !k.description.is_empty() {
        g.add(&me, &rdfs("comment"), &text(&k.description));
        out.push(entry("description", ""));
    }
    let parent = k.is_a.as_ref();
    if let Some((_, up)) = parent.and_then(|p| resolved(&v.kinds, &file.ns, &p.value)) {
        g.add(&me, &rdfs("subClassOf"), &n.kind(&up));
        out.push(entry("is_a", &up));
    }
    for key in &k.required {
        let parts = [
            (sh("path"), n.field(key)),
            (sh("minCount"), int(1)),
            (sh("minLength"), int(1)),
        ];
        property(g, &me, &format!("{entity}\nrequired\n{key}"), &parts);
        out.push(entry("required", key));
    }
    for f in &k.fields {
        let parts = field(g, n, &format!("{entity}\nfield\n{}", f.key.value), f);
        property(g, &me, &format!("{entity}\nfield\n{}", f.key.value), &parts);
        out.push(entry("field", &f.key.value));
    }
    let named = k.lifecycle.as_deref().map(|l| (l, file.ns.as_str()));
    if let Some((life, Table::Declared(l))) = named.map(|(l, ns)| (l, Table::of(v, ns, Some(l)))) {
        let states: Vec<Term> = l.states.iter().map(|s| text(s)).collect();
        let seed = format!("{entity}\nstates");
        let list = g.list(&seed, &states);
        let parts = [(sh("path"), n.field("lifecycle")), (sh("in"), list)];
        property(g, &me, &seed, &parts);
        out.push(entry("states", life));
    }
    true
}

/// A field's constraints: at most one value, of its datatype; an integer
/// within its bounds, or the signed 64-bit limits; `enum` as `sh:in` for
/// a string or an integer (a boolean's `enum` is not read natively).
fn field(g: &mut Graph, n: &Names, seed: &str, f: &FieldDecl) -> Vec<(Term, Term)> {
    let ty = super::nt::iri(super::nt::XSD, f.ty.value.word());
    let mut parts = vec![
        (sh("path"), n.field(&f.key.value)),
        (sh("maxCount"), int(1)),
        (sh("datatype"), ty),
    ];
    if f.ty.value == FieldType::Integer {
        let low = f.minimum.as_ref().map_or(i64::MIN, |b| b.value);
        let high = f.maximum.as_ref().map_or(i64::MAX, |b| b.value);
        parts.push((sh("minInclusive"), int(low)));
        parts.push((sh("maxInclusive"), int(high)));
    }
    if let (Some(all), false) = (&f.allowed, f.ty.value == FieldType::Boolean) {
        let one = |x: &crate::defs::Spanned<Allowed>| match &x.value {
            Allowed::Text(t) => text(t),
            Allowed::Int(i) => int(*i),
        };
        let items: Vec<Term> = all.iter().map(one).collect();
        parts.push((sh("in"), g.list(&format!("{seed}\nin"), &items)));
    }
    parts
}
