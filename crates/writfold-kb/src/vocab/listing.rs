//! `writfold kb vocab`: one row per kind, relation (declared and
//! built-in) and lifecycle with the number of instances, and the
//! `identity=` of the declarations. Without a vocabulary: unknown
//! (`no-vocabulary`, exit 2). A definition that does not read is an
//! `invalid` row with its diagnostics. Tested IO.
use super::{Kind, Lifecycle, Relation, Vocabulary};
use crate::emit::{Answer, Row};
use crate::error::Result;
use crate::session::Session;
use crate::write::record::LINK_TYPES;
use std::collections::BTreeMap;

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

fn kind_row(k: &Kind, assets: usize) -> Row {
    let mut text = format!("{} assets={assets}", k.description);
    if let Some(l) = &k.lifecycle {
        text.push_str(&format!(" lifecycle={l}"));
    }
    if !k.required.is_empty() {
        text.push_str(&format!(" required={}", k.required.join(",")));
    }
    row("kind", (&k.name, "declared"), text, (&k.at.path, k.at.line))
}

fn ends(r: &Relation) -> String {
    let side = |w: &Option<super::Words>| match w {
        Some(w) => w.words.join("|"),
        None => "any".to_owned(),
    };
    format!("{} -> {}", side(&r.from), side(&r.to))
}

fn relation_row(r: &Relation, links: usize) -> Row {
    let mut text = format!("{} {} links={links}", r.description, ends(r));
    if let Some(l) = &r.lifecycle {
        text.push_str(&format!(" lifecycle={l}"));
    }
    row(
        "relation",
        (&r.name, "declared"),
        text,
        (&r.at.path, r.at.line),
    )
}

fn lifecycle_row(l: &Lifecycle) -> Row {
    let mut text = format!(
        "{} states, {} changes",
        l.states.len(),
        l.edges.len() + l.past.len()
    );
    if !l.finals.is_empty() {
        text.push_str(&format!(", final: {}", l.finals.join(",")));
    }
    row(
        "lifecycle",
        (&l.name, "declared"),
        text,
        (&l.at.path, l.at.line),
    )
}

fn invalid<T>(kind: &'static str, files: &[super::Parsed<T>], out: &mut Vec<Row>) {
    for file in files {
        if let Err(problem) = &file.value {
            out.push(crate::defs::invalid_row(kind, &file.stem, problem, None));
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

/// The `kb vocab` answer.
pub fn answer(session: &Session<'_>) -> Result<Answer> {
    let Some(v) = session.vocabulary() else {
        return Ok(super::check::none());
    };
    let (assets, links) = (
        count(session, "asset", "kind")?,
        count(session, "relationship", "type")?,
    );
    let mut answer = Answer::default();
    answer.rows.extend(
        v.kinds
            .read()
            .map(|k| kind_row(k, assets.get(&k.name).copied().unwrap_or(0))),
    );
    for r in v.relations.read() {
        answer
            .rows
            .push(relation_row(r, links.get(&r.name).copied().unwrap_or(0)));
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
    answer.rows.extend(v.lifecycles.read().map(lifecycle_row));
    answer.rows.extend(invalid_rows(v));
    answer.counts = vec![
        ("kinds", v.kinds.read().count()),
        ("lifecycles", v.lifecycles.read().count()),
    ];
    let declared = v.relations.read().count();
    answer
        .words
        .push(("relations", format!("{declared}+{}", LINK_TYPES.len())));
    answer
        .words
        .push(("identity", super::check::short(&v.identity())));
    answer.partial = !v.problems().is_empty();
    if answer.partial {
        answer.report = Some(v.report());
        answer.flagged = true;
    }
    Ok(answer)
}
