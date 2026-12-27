//! `uses` and `context` of a vocabulary reference (#307):
//! `uses kind:service` lists what cites the declaration (or a part of
//! it), each row with the verdict its citation reads now;
//! `context kind:service` shows the declaration: its chain, its fields
//! with the kind each comes from, the relations in and out, its
//! lifecycle, and how many records and citations use it. The facts are
//! the normal form's ([`crate::vocab::normal`]) and the edges table's;
//! no decision is made here. Tested IO.
use super::{BOUNDARY, link, node_row, unknown};
use crate::emit::{Answer, More, Row};
use crate::error::Result;
use crate::index::query::{self, Edge};
use crate::session::Session;
use crate::stale::Cite;
use crate::stale::vocab_cite;
use crate::vocab::cited::{Located, Lookup};
use crate::vocab::vref::{Sort, VRef};
use serde_json::Value;

fn cite_of(session: &Session<'_>, edge: &Edge) -> Result<Option<Cite>> {
    let Some(ord) = edge.cite else {
        return Ok(None);
    };
    let sql = format!(
        "SELECT {} FROM citations WHERE path = ?1 AND ord = ?2",
        crate::verbs::stale::CITE_COLUMNS
    );
    let found = rusqlite::OptionalExtension::optional(session.conn.query_row(
        &sql,
        (&edge.path, ord),
        crate::verbs::stale::read_cite,
    ))?;
    Ok(found)
}

/// `uses <reference>`: the citations of the declaration, with verdicts.
pub fn uses(session: &Session<'_>, target: &str, r: &VRef) -> Result<Answer> {
    let node = r.node();
    let limit = super::impact::work();
    let (edges, truncated) = query::edges_within(&session.conn, &node, false, limit)?;
    let lookup = Lookup::new(session.vocabulary());
    let head = session.pin.label();
    let mut answer = Answer::default();
    for edge in edges {
        let Some(cite) = cite_of(session, &edge)? else {
            continue;
        };
        if r.part.is_some() && cite.field("id").as_deref() != Some(&r.to_string()) {
            continue;
        }
        let verdict = vocab_cite::check(&lookup, &cite, &head).verdict;
        let mut row = node_row(session, &edge.src)?;
        row.section = Some(row.kind);
        row.more.push(link(&edge));
        row.more.push(More {
            label: "cites",
            text: format!(
                "{} [{}]",
                cite.field("id").unwrap_or_default(),
                verdict.name()
            ),
            path: Some(edge.path.clone()),
            line: Some(edge.line),
            status: Some(verdict.name().to_owned()),
            flags: match verdict.name() {
                "fresh" => Vec::new(),
                other => vec![other.to_owned()],
            },
            ..More::default()
        });
        answer.rows.push(row);
    }
    if truncated {
        answer.partial = true;
        answer.notes.push(format!(
            "stopped at the work limit of {limit} links (WRITFOLD_KB_WORK): more referrers exist than are shown"
        ));
    }
    if answer.rows.is_empty() {
        let declared = matches!(
            lookup.locate(r, None),
            Located::One { .. } | Located::Unread { .. } | Located::Many(_)
        );
        if !declared {
            return unknown(session, "unresolved-id", target, &[]);
        }
        answer.notes.push(BOUNDARY.to_owned());
    }
    answer.notes.push(format!(
        "citations of {node}; a verdict is read from the vocabulary as it is now, and reliance that no citation names is not traced"
    ));
    Ok(answer)
}

fn names(entry: &Value, key: &str) -> Vec<String> {
    let list = entry.get(key).and_then(Value::as_array);
    let one = |v: &Value| v.as_str().map(str::to_owned);
    list.map_or_else(Vec::new, |a| a.iter().filter_map(one).collect())
}

fn line(label: &'static str, text: String) -> More {
    More {
        label,
        text,
        ..More::default()
    }
}

/// The kinds a relation entry names at one end (`from` or `to`), from
/// `pairs` when it declares them (#941, #1854); empty when any kind may
/// stand there.
fn side(rel: &Value, end: &str) -> Vec<String> {
    let Some(pairs) = rel.get("pairs").and_then(Value::as_array) else {
        return names(rel, end);
    };
    let one = |p: &Value| p[end].as_str().map(str::to_owned);
    let mut out: Vec<String> = pairs.iter().filter_map(one).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// How many records carry `word` under `key` in their JSON.
fn counted(session: &Session<'_>, kind: &str, key: &str, word: &str) -> Result<usize> {
    let sql = format!(
        "SELECT COUNT(*) FROM records WHERE kind = ?1 AND json_extract(extra, '$.{key}') = ?2"
    );
    let n: i64 = session.conn.query_row(&sql, (kind, word), |r| r.get(0))?;
    Ok(usize::try_from(n).unwrap_or(0))
}

/// The lines of a kind: chain, fields, lifecycle, relations in and out.
fn of_kind(session: &Session<'_>, entry: &Value, doc: &Value, name: &str) -> Result<Vec<More>> {
    let mut out = Vec::new();
    let ancestors = names(entry, "ancestors");
    if !ancestors.is_empty() {
        out.push(line(
            "chain",
            format!("{name} -> {}", ancestors.join(" -> ")),
        ));
    }
    for f in entry["fields"].as_array().into_iter().flatten() {
        let text = format!(
            "{}: {} (from {})",
            f["key"].as_str().unwrap_or_default(),
            f["type"].as_str().unwrap_or_default(),
            f["from"].as_str().unwrap_or_default()
        );
        out.push(line("field", text));
    }
    if let Some(l) = entry["lifecycle"]["name"].as_str() {
        let from = entry["lifecycle"]["from"].as_str().unwrap_or_default();
        out.push(line("lifecycle", format!("{l} (from {from})")));
    }
    for rel in doc["relations"].as_array().into_iter().flatten() {
        let relation = rel["name"].as_str().unwrap_or_default();
        for (end, way) in [("from", "out"), ("to", "in")] {
            // A record of a subkind stands wherever its ancestor does.
            let stands = |k: &String| k == name || ancestors.contains(k);
            if side(rel, end).iter().any(stands) {
                out.push(line("relation", format!("{relation} ({way})")));
            }
        }
    }
    let n = counted(session, "asset", "kind", name)?;
    out.push(line(
        "records",
        format!("{n} asset record(s) are of this kind"),
    ));
    Ok(out)
}

fn of_relation(session: &Session<'_>, entry: &Value, name: &str) -> Result<Vec<More>> {
    let end = |key: &str| match side(entry, key) {
        kinds if kinds.is_empty() => "any kind".to_owned(),
        kinds => kinds.join(", "),
    };
    // Several pairs are no product of two lists: they are shown as pairs.
    let pairs = entry.get("pairs").and_then(Value::as_array);
    let mut out = match pairs.filter(|p| p.len() > 1) {
        Some(pairs) => {
            let one = |p: &Value| Some(format!("{} -> {}", p["from"].as_str()?, p["to"].as_str()?));
            let all: Vec<String> = pairs.iter().filter_map(one).collect();
            vec![line("pairs", all.join(", "))]
        }
        None => vec![line("from", end("from")), line("to", end("to"))],
    };
    if let Some(l) = entry["lifecycle"].as_str() {
        out.push(line("lifecycle", l.to_owned()));
    }
    let n = counted(session, "relationship", "type", name)?;
    out.push(line(
        "records",
        format!("{n} relationship record(s) use this relation"),
    ));
    Ok(out)
}

fn of_lifecycle(entry: &Value, doc: &Value, name: &str) -> Vec<More> {
    let mut out = Vec::new();
    let states: Vec<&str> = (entry["states"].as_array().into_iter().flatten())
        .filter_map(|s| s["state"].as_str())
        .collect();
    out.push(line("states", states.join(", ")));
    for e in entry["edges"].as_array().into_iter().flatten() {
        let gates = names(e, "needs");
        let needs = match gates.is_empty() {
            true => String::new(),
            false => format!(" needs {}", gates.join(", ")),
        };
        let text = format!(
            "{} -> {} ({}){needs}",
            e["from"].as_str().unwrap_or_default(),
            e["to"].as_str().unwrap_or_default(),
            e["way"].as_str().unwrap_or_default()
        );
        out.push(line("edge", text));
    }
    for k in doc["kinds"].as_array().into_iter().flatten() {
        if k["lifecycle"]["name"].as_str() == Some(name) {
            out.push(line(
                "kind",
                k["name"].as_str().unwrap_or_default().to_owned(),
            ));
        }
    }
    out
}

/// `context <reference>`: the declaration and what uses it.
pub fn context(session: &Session<'_>, target: &str, r: &VRef) -> Result<Answer> {
    let lookup = Lookup::new(session.vocabulary());
    let Located::One { name, .. } = lookup.locate(
        &VRef {
            part: None,
            ..r.clone()
        },
        None,
    ) else {
        return unknown(session, "unresolved-id", target, &[]);
    };
    let doc = lookup.document();
    let key = match r.sort {
        Sort::Kind => "kinds",
        Sort::Relation => "relations",
        Sort::Lifecycle => "lifecycles",
    };
    let found = doc[key].as_array().into_iter().flatten();
    let Some(entry) = found
        .into_iter()
        .find(|e| e["name"].as_str() == Some(&name))
    else {
        return unknown(session, "unresolved-id", target, &[]);
    };
    let mut more = match r.sort {
        Sort::Kind => of_kind(session, entry, doc, &name)?,
        Sort::Relation => of_relation(session, entry, &name)?,
        Sort::Lifecycle => of_lifecycle(entry, doc, &name),
    };
    let node = r.node();
    let (cites, _) = query::edges_within(&session.conn, &node, false, super::impact::work())?;
    more.push(line(
        "cited",
        format!("{} citation(s); writfold kb uses {node}", cites.len()),
    ));
    let text = entry["description"].as_str().unwrap_or_default().to_owned();
    let row = Row {
        kind: r.sort.word(),
        id: node,
        text,
        path: entry["at"]["path"].as_str().map(str::to_owned),
        line: entry["at"]["line"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok()),
        more,
        ..Row::default()
    };
    Ok(Answer {
        rows: vec![row],
        ..Answer::default()
    })
}
