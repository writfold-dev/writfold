//! `kb export --graph`, the assets (#330): each asset record a node typed
//! by its kind, each key a value on `field:<key>` (a string, a signed
//! 64-bit integer or a boolean as such; anything else as `rdf:JSON`, which
//! no datatype takes, so an invalid present value is never turned into
//! absence). A `required` key no field types is written only when the
//! native reading finds it present. For a counted relation, one direct
//! edge per distinct live end, as the count reader computes them, traced
//! to its links. A record the profile cannot carry exactly is still
//! written and is left over in the account. Tested IO.
use super::names::{Names, a};
use super::nt::{Graph, RDF, Term, blank, boolean, int, iri, json, text};
use super::profile::Entry;
use super::shapes::Kept;
use crate::error::Result;
use crate::index::query::{self, Rec};
use crate::session::Session;
use crate::vocab::Vocabulary;
use crate::vocab::counted::live;
use crate::vocab::names::Found;
use crate::vocab::places_rel::Table;
use crate::vocab::snapshot::Snapshot;
use serde_json::{Map, Value};

/// What a kind's chain asks of an asset's keys.
#[derive(Default)]
struct Asks {
    typed: Vec<String>,
    required: Vec<String>,
    life: bool,
}

fn asks(v: &Vocabulary, at: usize) -> Asks {
    let mut out = Asks::default();
    for i in v.chain(at).0 {
        let Some(Ok(k)) = v.kinds.files.get(i).map(|f| &f.value) else {
            continue;
        };
        out.typed
            .extend(k.fields.iter().map(|f| f.key.value.clone()));
        out.required.extend(k.required.iter().cloned());
    }
    out.life = v
        .lifecycle_of(at)
        .is_some_and(|(name, ns)| matches!(Table::of(v, ns, Some(name)), Table::Declared(_)));
    out
}

/// The asset and relationship records, and the inventory files that did
/// not read.
pub fn project(
    session: &Session<'_>,
    (v, kept): (Option<&Vocabulary>, &Kept),
    (n, g): (&Names, &mut Graph),
    out: &mut Vec<Entry>,
) -> Result<()> {
    super::graph_rel::unread(&session.conn, out)?;
    let ends = session.snapshot();
    for rec in query::records(&session.conn, "kind = 'asset' ORDER BY id", &[])? {
        asset((v, kept, ends), &rec, (n, &mut *g), out);
    }
    let clause = "kind = 'relationship' ORDER BY id";
    for rec in query::records(&session.conn, clause, &[])? {
        super::graph_rel::record((v, kept, &session.conn), &rec, (n, &mut *g), out);
    }
    Ok(())
}

/// A value as its literal.
pub fn value(v: &Value) -> Term {
    match v {
        Value::String(s) => text(s),
        Value::Bool(b) => boolean(*b),
        Value::Number(num) => num.as_i64().map_or_else(|| json(v), int),
        other => json(other),
    }
}

/// The kind an asset's `kind` names, carried, or why not.
fn kind_of(
    v: Option<&Vocabulary>,
    kept: &Kept,
    word: Option<&str>,
) -> std::result::Result<(usize, String), String> {
    let (Some(v), Some(word)) = (v, word) else {
        return Err("it has no kind, or no vocabulary is declared".into());
    };
    match v.kinds.find("", word) {
        Found::One(at) if kept.kinds.get(at).copied().unwrap_or(false) => Ok((
            at,
            v.kinds
                .files
                .get(at)
                .map_or_else(|| word.to_owned(), |f| f.qname()),
        )),
        Found::One(_) => Err(format!("its kind {word} is not carried")),
        Found::Many(_) => Err(format!("its kind {word} is ambiguous")),
        Found::Missing => Err(format!(
            "its kind {word} is not declared: no shape targets it"
        )),
    }
}

type Ctx<'a> = (Option<&'a Vocabulary>, &'a Kept, &'a Snapshot);

fn asset((v, kept, ends): Ctx<'_>, rec: &Rec, (n, g): (&Names, &mut Graph), out: &mut Vec<Entry>) {
    let me = n.asset(&rec.id);
    let mut left: Vec<String> = Vec::new();
    let word = rec.field("kind");
    let found = kind_of(v, kept, word.as_deref());
    let asks = match (&found, v) {
        (Ok((at, q)), Some(v)) => {
            g.add(&me, &a(), &n.kind(q));
            asks(v, *at)
        }
        (Err(why), _) => {
            if let Some(w) = &word {
                g.add(&me, &a(), &n.kind(w));
            }
            left.push(why.clone());
            Asks::default()
        }
        (Ok(_), None) => Asks::default(),
    };
    let raw: Map<String, Value> = match serde_json::from_str(&rec.extra) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    };
    for (key, val) in raw
        .iter()
        .filter(|(k, _)| !matches!(k.as_str(), "id" | "kind"))
    {
        let (typed, required) = (asks.typed.contains(key), asks.required.contains(key));
        let blank_text = val
            .as_str()
            .is_some_and(|s| !s.is_empty() && s.trim().is_empty());
        if typed && required && blank_text {
            left.push(format!(
                "{key} is a blank string: presence after trimming is not carried"
            ));
        }
        let clean = val
            .as_str()
            .is_some_and(|s| !s.trim().is_empty() && s.trim() == s);
        if key == "lifecycle" && asks.life && !clean {
            left.push(
                "its lifecycle is not one untrimmed string: the state word is not carried".into(),
            );
        }
        if typed || !required || rec.field(key).is_some() {
            g.add(&me, &n.field(key), &value(val));
        }
    }
    if let Some(v) = v {
        edges(
            (v, kept, ends),
            (rec, found.ok().map(|f| f.1)),
            (n, g),
            &mut left,
        );
    }
    let entry = Entry::new(&format!("asset:{}", rec.id), "asset", &rec.id).at(&rec.path, rec.line);
    out.push(match left.is_empty() {
        true => entry,
        false => entry.left(left.join("; ")),
    });
}

/// The direct edges of an asset over every counted relation carried.
fn edges(
    (v, kept, ends): (&Vocabulary, &Kept, &Snapshot),
    (rec, kind): (&Rec, Option<String>),
    (n, g): (&Names, &mut Graph),
    left: &mut Vec<String>,
) {
    let me = n.asset(&rec.id);
    for (at, file) in v.relations.files.iter().enumerate() {
        let counted = file.value.as_ref().is_ok_and(|r| r.each_from.is_some());
        if !counted || !kept.relations.get(at).copied().unwrap_or(false) {
            continue;
        }
        let q = file.qname();
        let (seen, whole) = live(v, file, ends, (&rec.id, kind.as_deref()));
        if !whole {
            left.push(format!("its count over {q} cannot be told: a relationship file did not read or an end does not resolve"));
        }
        for (to, paths) in seen {
            let (edge, target) = (n.relation(&q), n.asset(&to));
            g.add(&me, &edge, &target);
            let statement = blank(&format!("edge\n{}\n{q}\n{to}", rec.id));
            g.add(&statement, &a(), &iri(RDF, "Statement"));
            g.add(&statement, &iri(RDF, "subject"), &me);
            g.add(&statement, &iri(RDF, "predicate"), &edge);
            g.add(&statement, &iri(RDF, "object"), &target);
            for path in paths {
                let id = format!("rel:{}", crate::layout::stem(&path));
                g.add(&n.record(&id), &n.of_record("edge"), &statement);
            }
        }
    }
}
