//! `context <id|alias|locator|ticket>`: everything around one thing.
use super::{ambiguous, cached_verdicts, record_row, unknown, via};
use crate::emit::{Answer, More, Row};
use crate::error::Result;
use crate::index::query::{self, Rec, Resolved};
use crate::session::Session;
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};

/// Open-ended ticket and investigation states; others are closed.
fn closed(rec: &Rec) -> bool {
    matches!(
        (rec.kind.as_str(), rec.status.as_deref()),
        ("ticket", Some("done" | "n/a")) | ("investigation", Some("concluded" | "abandoned"))
    )
}

/// Order of incoming referrer kinds.
fn rank(kind: &str) -> u8 {
    match kind {
        "ticket" => 0,
        "investigation" => 1,
        "signature" => 2,
        "runbook" => 3,
        "decision" => 4,
        "dossier" => 5,
        _ => 6,
    }
}

pub fn context(session: &Session<'_>, target: &str, walk: (usize, &[String])) -> Result<Answer> {
    session.pinned_answer(|| read(session, target, walk))
}

fn read(session: &Session<'_>, target: &str, (depth, rels): (usize, &[String])) -> Result<Answer> {
    if let Some(r) = crate::vocab::vref::parse(target) {
        return super::vocab_refs::context(session, target, &r);
    }
    let rec = match query::resolve(&session.conn, target)? {
        Resolved::One(rec) => *rec,
        Resolved::Many(candidates) => return Ok(ambiguous(session, target, &candidates)),
        Resolved::None => return unknown(session, "unresolved-id", target, &[]),
    };
    let mut answer = Answer::default();
    let home = query::record(&session.conn, &format!("dossier:{}", rec.id))?;
    let mut row = primary(session, &rec);
    let live = super::why::live(&rec);
    let mut details = Vec::new();
    if live {
        let source = super::decision_source::read(session, &rec);
        row.more
            .push(super::decision::acceptance(&rec, &source, &mut answer));
        if session.at.is_none() {
            details = super::decision::context(
                session,
                &rec,
                source.is_ok(),
                home.as_ref(),
                &mut row,
                &mut answer,
            );
        }
    }
    answer.rows.push(row);
    if live {
        super::disputes::attach(session, &mut answer);
    }
    let mut shown: BTreeSet<String> = BTreeSet::from([rec.id.clone()]);
    siblings(session, &rec, &mut answer, &mut shown)?;
    neighbours(session, &rec, &mut answer, &mut shown, (depth, rels))?;
    answer
        .notes
        .extend(super::impact::rel_notes(session, rels)?);
    if let Some(file) = &home {
        dossier(session, file, &mut answer)?;
    }
    runs(session, &rec, &mut answer, &shown)?;
    if !live && session.at.is_none() {
        details = cached(session, &rec, home.as_ref(), &mut answer)?;
    }
    answer.rows.extend(details);
    super::material::append(session, &rec, &mut answer)?;
    Ok(answer)
}

fn cached(
    session: &Session<'_>,
    rec: &Rec,
    home: Option<&Rec>,
    answer: &mut Answer,
) -> Result<Vec<Row>> {
    let mut paths = vec![rec.path.clone()];
    if let Some(file) = home {
        paths.push(file.path.clone());
    }
    let (rows, unchecked) = cached_verdicts(session, &paths, 5)?;
    if !rows.is_empty() {
        answer.counts.push(("stale", rows.len()));
    }
    if unchecked > 0 {
        answer.notes.push(format!(
            "{unchecked} citation(s) in the home files have no cached verdict; run `writfold kb stale {}`",
            rec.path
        ));
    }
    Ok(rows)
}

fn primary(session: &Session<'_>, rec: &Rec) -> Row {
    let mut row = crate::vocab::counted::row(session, rec);
    for key in ["kind", "owner", "locator", "projects", "verified_at", "ttl"] {
        if let Some(value) = rec.field(key).filter(|_| rec.kind == "asset") {
            row.more.push(More {
                label: "field",
                text: format!("{key}={value}"),
                ..More::default()
            });
        }
    }
    if let Some(summary) = &rec.summary {
        row.more.push(More {
            label: "summary",
            text: summary.clone(),
            ..More::default()
        });
    }
    row
}

/// Assets sharing this asset's locator.
fn siblings(
    session: &Session<'_>,
    rec: &Rec,
    answer: &mut Answer,
    shown: &mut BTreeSet<String>,
) -> Result<()> {
    let Some(locator) = rec.field("locator").filter(|_| rec.kind == "asset") else {
        return Ok(());
    };
    let found = query::records(
        &session.conn,
        "kind = 'asset' AND json_extract(extra, '$.locator') = ?1 AND id <> ?2 ORDER BY id",
        &[&locator, &rec.id],
    )?;
    for sibling in found {
        let mut row = record_row(session, &sibling);
        row.more.push(More {
            label: "via",
            text: format!("same locator {locator}"),
            ..More::default()
        });
        shown.insert(sibling.id.clone());
        answer.rows.push(row);
    }
    Ok(())
}

/// Depth 1 (homes, referrers, targets) then a bounded breadth-first walk;
/// the trailer counts the frontier left unvisited.
fn neighbours(
    session: &Session<'_>,
    rec: &Rec,
    answer: &mut Answer,
    shown: &mut BTreeSet<String>,
    (depth, rels): (usize, &[String]),
) -> Result<()> {
    let mut level = vec![rec.id.clone()];
    let mut frontier = 0usize;
    let limit = super::impact::work();
    let (mut examined, mut truncated) = (0usize, false);
    for step in 1..=depth.max(1) + 1 {
        let mut found: BTreeMap<(u8, String), (Rec, More)> = BTreeMap::new();
        let mut next = Vec::new();
        for id in &level {
            let mut both = Vec::new();
            for outgoing in [true, false] {
                let room = limit.saturating_sub(examined);
                let (edges, more) = query::edges_within(&session.conn, id, outgoing, room)?;
                examined = examined.saturating_add(edges.len());
                truncated = truncated || more;
                both.extend(edges.into_iter().map(|e| (e, outgoing)));
            }
            for (edge, outgoing) in both {
                let other = if outgoing { &edge.dst } else { &edge.src };
                if shown.contains(other)
                    || (!rels.is_empty() && !rels.contains(&edge.rel))
                    || !matches!(edge.status.as_str(), "explicit" | "confirmed")
                    || !matches!(edge.origin.as_str(), "authored" | "field")
                {
                    continue;
                }
                if step > depth.max(1) {
                    frontier += 1;
                    continue;
                }
                let Some(neighbour) = query::record(&session.conn, other)? else {
                    continue;
                };
                if closed(&neighbour) || neighbour.kind == "dossier" {
                    continue;
                }
                let rel = if outgoing {
                    edge.rel.clone()
                } else {
                    format!("{} (from)", edge.rel)
                };
                let more = via(&rel, id, &edge.path, edge.line);
                found
                    .entry((rank(&neighbour.kind), neighbour.id.clone()))
                    .or_insert((neighbour, more));
            }
        }
        for ((_, id), (neighbour, more)) in found {
            let mut row = record_row(session, &neighbour);
            row.more.push(more);
            if step > 1 {
                row.flags.push(format!("depth={step}"));
            }
            answer.rows.push(row);
            shown.insert(id.clone());
            // A project is a home, not a dependency: the walk stops there.
            if neighbour.kind != "project" {
                next.push(id);
            }
        }
        level = next;
    }
    if frontier > 0 {
        answer.counts.push(("frontier", frontier));
    }
    if truncated {
        answer.partial = true;
        answer.notes.push(format!(
            "stopped at the work limit of {limit} links (WRITFOLD_KB_WORK): more neighbours exist than are shown"
        ));
    }
    Ok(())
}

fn dossier(session: &Session<'_>, dossier: &Rec, answer: &mut Answer) -> Result<()> {
    let mut statement = session
        .conn
        .prepare_cached("SELECT name, line_first FROM sections WHERE path = ?1 ORDER BY ord")?;
    let headings = statement
        .query_map([&dossier.path], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut row = record_row(session, dossier);
    for (name, line) in headings {
        row.more.push(More {
            extra: Vec::new(),
            status: None,
            label: "section",
            text: name,
            path: Some(dossier.path.clone()),
            line: Some(line),
            flags: Vec::new(),
        });
    }
    answer.rows.push(row);
    Ok(())
}

/// The paths under `runs/` of the files that hold `phrase`, in order: what
/// `SELECT DISTINCT path FROM fts WHERE fts MATCH ?1 AND path LIKE 'runs/%'
/// ORDER BY path` gave.
///
/// That statement loaded the whole text of every file that holds the phrase
/// to test its path: FTS5 loads every column of a row it returns (#1231).
/// So the match is asked for rowids alone, which reads no row, and the
/// paths come from `text_rows`, which has each file's path once. A matched
/// row that `text_rows` does not hold is damage, as it was when FTS5 read
/// the row itself; nothing is answered from the rows that are left.
fn mentioning(conn: &Connection, phrase: &str) -> Result<Vec<String>> {
    let _held = crate::index::search::snapshot(conn)?;
    let matching = conn
        .prepare_cached("SELECT rowid FROM fts WHERE fts MATCH ?1")?
        .query_map([phrase], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<BTreeSet<_>>>()?;
    if matching.is_empty() {
        return Ok(Vec::new());
    }
    // The table itself, not its index on `path`, so each page is read once;
    // the order is made here (`ORDER BY path` compared bytes, as `sort`).
    let mut every = conn.prepare_cached("SELECT path, row, path LIKE 'runs/%' FROM text_rows")?;
    let mut rows = every.query([])?;
    let mut found = 0_usize;
    let mut paths = Vec::new();
    while let Some(row) = rows.next()? {
        if matching.contains(&row.get::<_, i64>(1)?) {
            found = found.saturating_add(1);
            if row.get::<_, bool>(2)? {
                paths.push(row.get::<_, String>(0)?);
            }
        }
    }
    if found != matching.len() {
        return Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
            Some("a matched row is missing from the table of paths".into()),
        )
        .into());
    }
    paths.sort();
    Ok(paths)
}

/// Runs whose files mention the ID.
fn runs(
    session: &Session<'_>,
    rec: &Rec,
    answer: &mut Answer,
    shown: &BTreeSet<String>,
) -> Result<()> {
    let phrase = format!("\"{}\"", rec.id.replace('"', "\"\""));
    let paths = mentioning(&session.conn, &phrase)?;
    let mut seen = BTreeSet::new();
    for path in paths {
        let Some(directory) = path.split('/').nth(1) else {
            continue;
        };
        let manifest = format!("runs/{directory}/manifest.json");
        let found = query::records(&session.conn, "path = ?1", &[&manifest])?;
        for run in found {
            if !shown.contains(&run.id) && seen.insert(run.id.clone()) {
                let mut row = record_row(session, &run);
                row.more.push(More {
                    extra: Vec::new(),
                    status: None,
                    label: "via",
                    text: "mentions".into(),
                    path: Some(path.clone()),
                    line: None,
                    flags: Vec::new(),
                });
                answer.rows.push(row);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
