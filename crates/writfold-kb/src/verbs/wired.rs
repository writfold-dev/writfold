//! `kb policy --use` (RFC 2026-12-19-wired-and-used, #727): for each
//! declared skill, gate, agent profile, delivery mode, tool and guard
//! rule, what names it (the definition graph, #766) and which records on
//! this clone name it. Always exit 0. The answer is never "unused": it is
//! "no record on this clone", and a source that was not read whole gives
//! `unknown`, never `none` ([`writfold_core::account::search`]). Reads
//! definitions and records only; writes nothing.
use super::wired_records::{Instructions, Records, Source, Tally, read as read_records};
use crate::defs::graph::{Graph, Node, NodeKind, Via};
use crate::emit::{Answer, Row};
use crate::error::Result;
use crate::session::Session;
use serde_json::{Value, json};
use std::path::Path;
use writfold_core::account::search;
use writfold_core::guard::Fact;

/// The kinds the table lists, in order.
const KINDS: [NodeKind; 6] = [
    NodeKind::Skill,
    NodeKind::Gate,
    NodeKind::Agent,
    NodeKind::Mode,
    NodeKind::Tool,
    NodeKind::Rule,
];

/// What a definition's record says.
enum Record<'a> {
    Counted(&'a Tally),
    None,
    Unknown(String),
}

/// The sources that could hold a record naming a `kind`.
fn sources(r: &Records, kind: NodeKind) -> Vec<&Source> {
    match kind {
        NodeKind::Skill | NodeKind::Agent | NodeKind::Tool => vec![&r.ledgers, &r.runs],
        NodeKind::Rule => vec![&r.log],
        _ => vec![&r.runs],
    }
}

fn record<'a>(r: &'a Records, kind: NodeKind, id: &str, none: &'a Tally) -> Record<'a> {
    let tally = r.tallies.get(&(kind.word(), id.to_owned()));
    let found = tally.is_some_and(|t| t.count > 0);
    let mut unknown: Vec<String> = Vec::new();
    for s in sources(r, kind) {
        match search(s.whole, found) {
            Fact::Met => return Record::Counted(tally.unwrap_or(none)),
            Fact::Unknown => unknown.push(format!("{} not read whole ({})", s.name, s.why)),
            Fact::Unmet => {}
        }
    }
    match unknown.is_empty() {
        true => Record::None,
        false => Record::Unknown(unknown.join("; ")),
    }
}

fn day(stamp: &Option<String>) -> &str {
    stamp.as_deref().map_or("", |s| s.get(..10).unwrap_or(s))
}

fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

fn counted(t: &Tally) -> String {
    let ledgers = t.sources.contains("ledger") || t.sources.contains("guard log");
    let places = match (ledgers, t.sources.contains("runs")) {
        (true, true) => "sessions and runs",
        (true, false) => "sessions",
        _ => "runs",
    };
    let within = format!("{} {places}", t.within.len()).replace("1 sessions", "1 session");
    let within = within.replace("1 runs", "1 run");
    let sources: Vec<&str> = t.sources.iter().copied().collect();
    format!(
        "{} in {within}, last {} ({})",
        t.count,
        day(&t.last),
        sources.join(", ")
    )
}

/// The edges that name node `i`, as JSON, and as the first words of the row.
fn named(g: &Graph, i: usize) -> (String, Vec<Value>, bool) {
    let edges: Vec<_> = g.named_by(i).collect();
    let json = (edges.iter())
        .map(|e| {
            let from = g.nodes.get(e.from);
            json!({"kind": from.map_or("", |n| n.kind.word()),
                "id": from.map_or("", |n| n.id.as_str()),
                "key": e.key, "file": e.at.file, "line": e.at.line,
                "via": if e.via == Via::Text { "text" } else { "key" }})
        })
        .collect();
    let text_only = !edges.is_empty() && edges.iter().all(|e| e.via == Via::Text);
    let first = edges.first().and_then(|e| g.nodes.get(e.from));
    let shown = match (first, edges.len()) {
        (None, _) => String::new(),
        (Some(n), 1) => format!("{} {}", n.kind.word(), n.id),
        (Some(n), more) => format!("{} {} (+{})", n.kind.word(), n.id, more - 1),
    };
    (shown, json, text_only)
}

/// One row of the table.
fn row(
    g: &Graph,
    reached: &[Option<crate::defs::graph_reach::Reached>],
    at: usize,
    r: &Records,
) -> Row {
    let none = Tally::default();
    let n: &Node = &g.nodes[at];
    let (shown, edges, text_only) = named(g, at);
    let mut flags: Vec<String> = Vec::new();
    let wired = match (n.kind, search(g.whole(), reached[at].is_some())) {
        (NodeKind::Rule, _) => String::new(),
        _ if n.file == "built-in" => "built-in".to_owned(),
        (_, Fact::Met) if shown.is_empty() => "person".to_owned(),
        (_, Fact::Met) => shown,
        (_, Fact::Unmet) => {
            flags.push("unreferenced".into());
            "none".to_owned()
        }
        (_, Fact::Unknown) => "unknown".to_owned(),
    };
    if text_only {
        flags.push("text-only".into());
    }
    let rec = record(r, n.kind, &n.id, &none);
    let said = match &rec {
        Record::Counted(t) => counted(t),
        Record::None => "none on this clone".to_owned(),
        Record::Unknown(why) => format!("unknown: {why}"),
    };
    let tally = match &rec {
        Record::Counted(t) => (*t).clone(),
        _ => Tally::default(),
    };
    let named_by = if wired.is_empty() { "-" } else { &wired };
    let mut row = Row {
        kind: n.kind.word(),
        id: n.id.clone(),
        text: format!("named-by={named_by} record={said}"),
        path: Some(n.file.clone()),
        line: Some(1),
        flags,
        section: Some("use"),
        ..Row::default()
    };
    row.extra.push(("named_by", Value::Array(edges)));
    row.extra.push((
        "called_by",
        if n.person {
            json!("person")
        } else {
            Value::Null
        },
    ));
    let whole = sources(r, n.kind).iter().all(|s| s.whole);
    let sources: Vec<&str> = tally.sources.iter().copied().collect();
    row.extra.push((
        "record",
        json!({"count": tally.count, "first": tally.first, "last": tally.last,
            "sources": sources, "whole": whole}),
    ));
    row
}

fn span(s: &Source) -> String {
    match (&s.first, &s.last) {
        (Some(_), Some(_)) => format!("{}..{}", day(&s.first), day(&s.last)),
        _ => "no stamps".to_owned(),
    }
}

/// The first line: the universe the records cover.
fn universe(r: &Records) -> String {
    format!(
        "records: {} {} (this clone only); guard log {} entries {} (this clone only); {} {} (tracked, as last fetched)",
        plural(r.ledgers.units, "session ledger"),
        span(&r.ledgers),
        r.log.units,
        span(&r.log),
        plural(r.runs.units, "run"),
        span(&r.runs),
    )
}

/// The skills' instruction files, as a ledger's read names them.
fn instructions(defs: &[crate::agents::Def]) -> Instructions {
    (defs.iter())
        .filter(|d| d.kind == crate::agents::DefKind::Skill)
        .filter_map(|d| match &d.instructions {
            crate::agents::Instructions::File(rel) => {
                let (in_repo, _) = crate::guard::skill_decl::file_of(&d.top, rel)?;
                Some((in_repo, d.id.clone()))
            }
            _ => None,
        })
        .collect()
}

/// The `kb policy --use` answer.
pub fn answer(session: &Session<'_>, cwd: &Path) -> Result<Answer> {
    let read = crate::defs::graph_kb::read(&session.ws.root, cwd);
    let records = read_records(session.ws, &instructions(&read.defs));
    let g = &read.graph;
    let mut roots = g.starts();
    roots.extend(
        (g.nodes.iter().enumerate())
            .filter(|(_, n)| n.person)
            .map(|(i, _)| i),
    );
    let reached = g.reached_from(&roots);
    let mut answer = Answer::default();
    answer.notes.push(universe(&records));
    for kind in KINDS {
        for (i, n) in g.nodes.iter().enumerate() {
            if n.kind == kind && n.read {
                answer.rows.push(row(g, &reached, i, &records));
            }
        }
    }
    let flagged = |f: &str, rows: &[Row]| {
        rows.iter()
            .filter(|r| r.flags.iter().any(|x| x == f))
            .count()
    };
    let no_record = answer
        .rows
        .iter()
        .filter(|r| r.text.contains("record=none"))
        .count();
    let unknown = answer
        .rows
        .iter()
        .filter(|r| r.text.contains("record=unknown"))
        .count();
    let complete = g.whole() && records.ledgers.whole && records.log.whole && records.runs.whole;
    answer.counts = vec![
        ("definitions", answer.rows.len()),
        ("unreferenced", flagged("unreferenced", &answer.rows)),
        ("no_record", no_record),
        ("record_unknown", unknown),
    ];
    answer
        .words
        .push(("sources", if complete { "whole" } else { "partial" }.into()));
    answer.notes.push(
        "\"no record on this clone\" is not \"unused\": ledgers and the guard log are local and never committed. Another clone or host adds its own by running this there."
            .into(),
    );
    Ok(answer)
}
