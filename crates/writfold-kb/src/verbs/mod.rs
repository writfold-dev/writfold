//! One typed query per verb, each returning an [`Answer`].
pub mod brief;
mod brief_runs;
pub mod context;
mod decision;
pub(crate) mod decision_source;
mod disputes;
pub mod eval;
pub mod find;
pub mod find_each;
pub mod home;
pub mod impact;
pub mod impact_manifest;
pub mod index;
pub mod material;
pub mod measured;
pub mod names;
pub mod narrowed;
pub mod path;
pub mod policy;
mod policy_defaults;
pub mod policy_open;
mod policy_open_read;
pub mod policy_paths;
mod policy_pin;
pub mod repos;
pub mod runs;
pub mod stale;
mod stale_assets;
mod stale_fresh;
mod stale_save;
pub mod status;
pub mod timeline;
mod tracker;
pub mod uses;
mod vocab_refs;
pub mod why;
pub mod wired;
mod wired_records;

use crate::emit::{Answer, More, Row};
use crate::error::Result;
use crate::index::query::{self, Edge, Rec};
use crate::layout::Kind;
use crate::session::Session;
use crate::time::Aged;
use rusqlite::OptionalExtension;

/// Shared by every unknown answer.
pub const BOUNDARY: &str = "absence in the KB is not evidence of absence in the world; check the sources, then record what you find";

/// The authored vocabulary of a kind's status field. Values outside it are
/// kept as opaque text and flagged, never rejected.
pub(crate) fn vocabulary(kind: &str) -> &'static [&'static str] {
    match kind {
        "asset" => &["active", "deprecated", "retired"],
        "relationship" => &["confirmed", "disputed", "explicit", "inferred", "retired"],
        "decision" => &[
            "accepted",
            "applied",
            "deferred",
            "draft",
            "landing",
            "proposed",
            "regressed",
            "rejected",
            "superseded",
            "verified",
        ],
        "ticket" => &[
            "blocked",
            "done",
            "in-progress",
            "investigating",
            "n/a",
            "todo",
        ],
        "investigation" => &["abandoned", "concluded", "monitoring", "open"],
        "signature" => &[
            "confirmed",
            "fix-in-progress",
            "fixed",
            "known-error",
            "retired",
            "suspected",
        ],
        _ => &[],
    }
}

/// The static row kind for a stored kind name.
pub fn kind_label(kind: &str) -> &'static str {
    Kind::parse(kind).map_or("record", Kind::as_str)
}

/// The standard row for a record, with its vocabulary and TTL flags. The
/// `vocab=` flag is the record's fit as `kb vocab check` judges it, counted
/// relations included (#382): one fit, read from the one snapshot.
pub fn record_row(session: &Session<'_>, rec: &Rec) -> Row {
    let judged = session.vocabulary().map(|v| {
        let snap =
            (rec.kind == "asset" && crate::vocab::counted::needed(v)).then(|| session.snapshot());
        crate::vocab::places::judge_with(v, &session.conn, rec, snap)
    });
    record_row_with(session, rec, judged.as_ref())
}

/// [`record_row`] for a record already judged against the vocabulary.
pub fn record_row_with(
    session: &Session<'_>,
    rec: &Rec,
    judged: Option<&crate::vocab::places::Judged>,
) -> Row {
    let mut flags = Vec::new();
    if rec.kind == "asset" {
        match stale_assets::aged(rec, session.now) {
            Aged::Past => flags.push("past-ttl".to_owned()),
            Aged::Unverifiable(_) => flags.push("unverifiable".to_owned()),
            Aged::Fresh | Aged::NotJudged => {}
        }
    }
    if let (Some(successor), Some("superseded")) =
        (rec.field("superseded_by"), rec.status.as_deref())
    {
        flags.push(format!("superseded→{successor}"));
    }
    let mut row = Row {
        kind: kind_label(&rec.kind),
        id: rec.id.clone(),
        status: rec.status.clone(),
        text: rec.label(),
        path: Some(rec.path.clone()),
        line: Some(rec.line),
        flags,
        ..Row::default()
    };
    crate::vocab::render::apply(&mut row, rec, judged);
    row
}

/// A continuation line for an edge: `via: <rel> <other>` at its provenance.
pub fn via(rel: &str, other: &str, path: &str, line: u32) -> More {
    More {
        extra: Vec::new(),
        status: None,
        label: "via",
        text: format!("{rel} {other}"),
        path: Some(path.to_owned()),
        line: Some(line),
        flags: Vec::new(),
    }
}

/// A continuation line naming an edge by relation and origin, at its
/// provenance: `via: <rel> (<origin>)`.
pub fn link(edge: &Edge) -> More {
    More {
        extra: Vec::new(),
        status: None,
        label: "via",
        text: format!("{} ({})", edge.rel, edge.origin),
        path: Some(edge.path.clone()),
        line: Some(edge.line),
        flags: Vec::new(),
    }
}

/// An ambiguous target: the candidates, and a refusal (exit 3).
pub fn ambiguous(session: &Session<'_>, target: &str, candidates: &[Rec]) -> Answer {
    Answer {
        rows: candidates
            .iter()
            .map(|rec| record_row(session, rec))
            .collect(),
        notes: vec![format!(
            "{target:?} names {} records; pass one ID",
            candidates.len()
        )],
        refused: true,
        ..Answer::default()
    }
}

/// An unknown answer: up to three nearest full-text rows and the boundary
/// note.
pub fn unknown(
    session: &Session<'_>,
    reason: &'static str,
    text: &str,
    kinds: &[&str],
) -> Result<Answer> {
    let mut rows = Vec::new();
    for (id, title, path) in query::nearest(&session.conn, text, 3, kinds)? {
        rows.push(Row {
            kind: "nearest",
            text: title.unwrap_or_default(),
            id,
            path: Some(path),
            ..Row::default()
        });
    }
    Ok(Answer {
        rows,
        notes: vec![BOUNDARY.to_owned()],
        unknown: Some(reason),
        ..Answer::default()
    })
}

/// Cached citation verdicts for the files given, worst first: rows for the
/// non-fresh ones, and the number of citations never checked.
pub fn cached_verdicts(
    session: &Session<'_>,
    paths: &[String],
    limit: usize,
) -> Result<(Vec<Row>, usize)> {
    let mut rows = Vec::new();
    let mut unchecked = 0usize;
    for path in paths {
        for cite in crate::stale::effective::cites(&session.conn, path)? {
            let Some(shown) = session.shown(&cite)? else {
                unchecked += 1;
                continue;
            };
            if shown.verdict == "fresh" {
                continue;
            }
            let mut row = stale::verdict_row(
                path,
                cite.line,
                &cite.raw,
                &shown.verdict,
                shown.head.as_deref(),
                shown.moved,
            );
            if let Some(r) = &shown.recorded {
                stale::label(&mut row, r);
            }
            rows.push(row);
        }
    }
    rows.sort_by_key(|row| stale::severity(row.status.as_deref().unwrap_or_default()));
    rows.truncate(limit);
    Ok((rows, unchecked))
}

/// A row for any graph node: a record, a plain document (`doc:<path>`), or
/// a node outside the KB (`code:`, `commit:`, `pr:`).
pub fn node_row(session: &Session<'_>, id: &str) -> Result<Row> {
    if let Some(rec) = query::record(&session.conn, id)? {
        return Ok(record_row(session, &rec));
    }
    if let Some(path) = id.strip_prefix("doc:") {
        let heading: Option<Option<String>> = session
            .conn
            .query_row("SELECT heading FROM files WHERE path = ?1", [path], |r| {
                r.get(0)
            })
            .optional()?;
        return Ok(Row {
            kind: "doc",
            id: id.to_owned(),
            text: heading.flatten().unwrap_or_default(),
            path: Some(path.to_owned()),
            ..Row::default()
        });
    }
    let kind = match id.split_once(':').map(|(k, _)| k) {
        Some("code") => "code",
        Some("commit") => "commit",
        Some("pr") => "pr",
        _ => "node",
    };
    Ok(Row {
        kind,
        id: id.to_owned(),
        ..Row::default()
    })
}

type Cached = (String, Option<u32>, Option<u32>, Option<String>);

/// The freshness of an edge, as flags: the worst cached verdict of its
/// provenance citation (or, for an authored relationship, of its evidence
/// locators), and `stale` when its source record is superseded, rejected
/// or retired. A citation never checked adds no flag.
pub fn edge_flags(session: &Session<'_>, edge: &Edge) -> Result<Vec<String>> {
    let wanted = |c: &crate::stale::Cite| match (edge.origin.as_str(), edge.cite) {
        ("cite", Some(ord)) => c.ord == ord,
        ("authored", None) => true,
        _ => false,
    };
    if !matches!(edge.origin.as_str(), "cite" | "authored") {
        return lifecycle(session, edge, Vec::new());
    }
    let mut verdicts: Vec<Cached> = Vec::new();
    for cite in crate::stale::effective::cites(&session.conn, &edge.path)? {
        if !wanted(&cite) {
            continue;
        }
        if let Some(shown) = session.shown(&cite)? {
            let (a, b, p) = shown.moved;
            verdicts.push((shown.verdict, a, b, p));
        }
    }
    verdicts.retain(|(verdict, ..)| verdict != "fresh");
    verdicts.sort_by_key(|(verdict, ..)| stale::severity(verdict));
    let flags = verdicts
        .into_iter()
        .next()
        .map(|(verdict, a, b, p)| vec![stale::flag(&verdict, (a, b, p))])
        .unwrap_or_default();
    lifecycle(session, edge, flags)
}

fn lifecycle(session: &Session<'_>, edge: &Edge, mut flags: Vec<String>) -> Result<Vec<String>> {
    let retired = query::record(&session.conn, &edge.src)?.is_some_and(|r| {
        matches!(
            r.status.as_deref(),
            Some("superseded" | "rejected" | "retired")
        )
    });
    if retired && !flags.iter().any(|f| f == "stale") {
        flags.push("stale".into());
    }
    Ok(flags)
}
