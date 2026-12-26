//! One typed query per verb, each returning an [`Answer`].
pub mod brief;
mod brief_runs;
pub mod context;
mod decision;
pub(crate) use crate::history::decision_source;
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

use crate::emit::{More, Row};
use crate::error::Result;
use crate::index::query::{self, Edge};
use crate::session::Session;
pub use crate::vocab::row::{
    BOUNDARY, ambiguous, kind_label, record_row, record_row_with, unknown,
};
use rusqlite::OptionalExtension;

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
