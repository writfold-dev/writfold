//! `writfold kb vocab`: one row per kind, relation (declared and
//! built-in) and lifecycle with the number of instances, and the
//! `identity=` of the declarations. Without a vocabulary: unknown
//! (`no-vocabulary`, exit 2). A definition that does not read is an
//! `invalid` row with its diagnostics. Tested IO.
use super::LINK_TYPES;
use super::builtin::{BUILTIN_KINDS, BuiltinKind};
use super::{FieldType, Kind, Lifecycle, Relation, Vocabulary};
use crate::emit::{Answer, Row};
use crate::error::Result;
use crate::session::Session;
use std::collections::BTreeMap;

/// Instances by record kind, for built-in kinds (`decision`, `ticket`, …).
fn count_records(session: &Session<'_>) -> Result<BTreeMap<String, usize>> {
    let mut statement = session
        .conn
        .prepare_cached("SELECT kind, COUNT(*) FROM records GROUP BY kind")?;
    let rows = statement.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let mut out = BTreeMap::new();
    for row in rows {
        let (kind, n) = row?;
        out.insert(kind, usize::try_from(n).unwrap_or(0));
    }
    Ok(out)
}

/// Instances by the word a JSON key carries, for one record kind.
fn count(session: &Session<'_>, kind: &str, key: &str) -> Result<BTreeMap<String, usize>> {
    let sql = format!(
        "SELECT json_extract(extra, '$.{key}'), COUNT(*) FROM records WHERE kind = ?1 GROUP BY 1"
    );
    let mut statement = session.conn.prepare_cached(&sql)?;
    let rows = statement.query_map([kind], |r| {
        Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?))
    })?;
    let mut out = BTreeMap::new();
    for row in rows {
        let (word, n) = row?;
        out.insert(word.unwrap_or_default(), usize::try_from(n).unwrap_or(0));
    }
    Ok(out)
}

fn row(kind: &'static str, (id, status): (&str, &str), text: String, at: (&str, u32)) -> Row {
    Row {
        kind,
        id: id.to_owned(),
        status: Some(status.to_owned()),
        text,
        path: Some(at.0.to_owned()),
        line: Some(at.1),
        ..Row::default()
    }
}

/// The inherited parts of a kind's row: its parent, and what each kind
/// above it adds (`required`, fields, the lifecycle).
fn inherited(v: &Vocabulary, at: usize, own: &Kind) -> String {
    let mut text = String::new();
    let (chain, whole) = v.chain(at);
    if !own.is_a.is_empty() {
        let mut names: Vec<&str> = own.is_a.iter().map(|p| p.value.as_str()).collect();
        if names.len() > 1 {
            names.sort_unstable();
        }
        text.push_str(&format!(" is_a={}", names.join(",")));
        if !whole {
            text.push_str(" (chain not read to a root)");
        }
    }
    for file in chain.iter().skip(1).filter_map(|i| v.kinds.files.get(*i)) {
        let Ok(k) = &file.value else { continue };
        let from = file.qname();
        if !k.required.is_empty() {
            text.push_str(&format!(" required[{from}]={}", k.required.join(",")));
        }
        if !k.fields.is_empty() {
            text.push_str(&format!(" fields[{from}]={}", fields(k)));
        }
        if let (Some(l), None) = (&k.lifecycle, &own.lifecycle) {
            text.push_str(&format!(" lifecycle[{from}]={l}"));
        }
    }
    text
}

fn fields(k: &Kind) -> String {
    let one = |f: &super::FieldDecl| {
        let form = f.format.as_ref();
        let form = form.map_or_else(String::new, |form| format!("({})", form.value.word()));
        let null = if f.nullable.is_some() { "?" } else { "" };
        let element = match (f.element(), &f.to) {
            (FieldType::Ref, Some(to)) => format!("ref->{}", to.words.join("|")),
            (element, _) => element.word().to_owned(),
        };
        let ty = match f.ty.value {
            FieldType::List => format!("list({element})"),
            _ => element,
        };
        format!("{}:{ty}{form}{null}", f.key.value)
    };
    k.fields.iter().map(one).collect::<Vec<_>>().join(",")
}

fn kind_row(v: &Vocabulary, at: usize, assets: usize) -> Option<Row> {
    let file = v.kinds.files.get(at)?;
    let k = file.value.as_ref().ok()?;
    let mut text = format!("{} assets={assets}", k.description);
    if let Some(l) = &k.lifecycle {
        text.push_str(&format!(" lifecycle={l}"));
    }
    if !k.required.is_empty() {
        text.push_str(&format!(" required={}", k.required.join(",")));
    }
    if !k.fields.is_empty() {
        text.push_str(&format!(" fields={}", fields(k)));
    }
    text.push_str(&inherited(v, at, k));
    let id = file.qname();
    Some(row(
        "kind",
        (&id, "declared"),
        text,
        (&k.at.path, k.at.line),
    ))
}

fn ends(r: &Relation) -> String {
    if let Some(p) = &r.pairs {
        let pairs = p.list.iter().map(|(a, b)| format!("{a} -> {b}"));
        return pairs.collect::<Vec<_>>().join(", ");
    }
    let side = |w: &Option<super::Words>| match w {
        Some(w) => w.words.join("|"),
        None => "any".to_owned(),
    };
    format!("{} -> {}", side(&r.from), side(&r.to))
}

fn relation_row(id: &str, r: &Relation, links: usize) -> Row {
    let mut text = format!("{} {} links={links}", r.description, ends(r));
    if let Some(l) = &r.lifecycle {
        text.push_str(&format!(" lifecycle={l}"));
    }
    row("relation", (id, "declared"), text, (&r.at.path, r.at.line))
}

fn lifecycle_row(id: &str, l: &Lifecycle) -> Row {
    let mut text = format!(
        "{} states, {} changes",
        l.states.len(),
        l.edges.len() + l.past.len()
    );
    if !l.finals.is_empty() {
        text.push_str(&format!(", final: {}", l.finals.join(",")));
    }
    row("lifecycle", (id, "declared"), text, (&l.at.path, l.at.line))
}

fn invalid<T>(kind: &'static str, files: &[super::Parsed<T>], out: &mut Vec<Row>) {
    for file in files {
        if let Err(problem) = &file.value {
            out.push(crate::defs::invalid_row(kind, &file.qname(), problem, None));
        }
    }
}

/// The `invalid` rows of the definitions that did not read.
pub fn invalid_rows(v: &Vocabulary) -> Vec<Row> {
    let mut out = Vec::new();
    invalid("kind", &v.kinds.files, &mut out);
    invalid("relation", &v.relations.files, &mut out);
    invalid("lifecycle", &v.lifecycles.files, &mut out);
    out
}

fn builtin_kind_row(b: &BuiltinKind, records: usize) -> Row {
    let mut text = format!("{} records={records}", b.description);
    if !b.states.is_empty() {
        text.push_str(&format!(" states={}", b.states.join(",")));
    }
    let fields: Vec<String> = b
        .fields
        .iter()
        .map(|f| {
            let form = f
                .format
                .map_or_else(String::new, |form| format!("({})", form.word()));
            format!("{}:{}{form}", f.key, f.ty.word())
        })
        .collect();
    if !fields.is_empty() {
        text.push_str(&format!(" fields={}", fields.join(",")));
    }
    if !b.relations.is_empty() {
        text.push_str(&format!(" relations={}", b.relations.join(",")));
    }
    Row {
        kind: "kind",
        id: b.name.to_owned(),
        status: Some("built-in".into()),
        text,
        ..Row::default()
    }
}

/// The `kb vocab` answer.
pub fn answer(session: &Session<'_>) -> Result<Answer> {
    let Some(v) = session.vocabulary() else {
        return Ok(super::check::none());
    };
    let (assets, links, records) = (
        count(session, "asset", "kind")?,
        count(session, "relationship", "type")?,
        count_records(session)?,
    );
    let mut answer = Answer::default();
    for (at, file) in v.kinds.files.iter().enumerate() {
        let n = assets.get(&file.qname()).copied().unwrap_or(0);
        answer.rows.extend(kind_row(v, at, n));
    }
    for b in BUILTIN_KINDS
        .iter()
        .filter(|b| v.kinds.get(b.name).is_none())
    {
        let n = records.get(b.name).copied().unwrap_or(0);
        answer.rows.push(builtin_kind_row(b, n));
    }
    for file in &v.relations.files {
        let Ok(r) = &file.value else { continue };
        let id = file.qname();
        let n = links.get(&id).copied().unwrap_or(0);
        answer.rows.push(relation_row(&id, r, n));
    }
    for ty in LINK_TYPES.iter().filter(|t| v.relations.get(t).is_none()) {
        let n = links.get(*ty).copied().unwrap_or(0);
        let text = format!("any -> any links={n}");
        answer.rows.push(Row {
            kind: "relation",
            id: (*ty).to_owned(),
            status: Some("built-in".into()),
            text,
            ..Row::default()
        });
    }
    for file in &v.lifecycles.files {
        let Ok(l) = &file.value else { continue };
        answer.rows.push(lifecycle_row(&file.qname(), l));
    }
    answer.rows.extend(invalid_rows(v));
    answer.counts = vec![("lifecycles", v.lifecycles.read().count())];
    let declared_kinds = v.kinds.read().count();
    let declared_rels = v.relations.read().count();
    answer
        .words
        .push(("kinds", format!("{declared_kinds}+{}", BUILTIN_KINDS.len())));
    answer
        .words
        .push(("relations", format!("{declared_rels}+{}", LINK_TYPES.len())));
    answer
        .words
        .push(("identity", super::check::short(&v.identity())));
    answer.document = Some(("vocabulary", super::normal::document(v)));
    answer.partial = !v.problems().is_empty();
    if answer.partial {
        answer.report = Some(v.report());
        answer.flagged = true;
    }
    Ok(answer)
}
