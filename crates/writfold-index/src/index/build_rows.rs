//! Per-file Phase A derivation and row-removal helpers for [`super`].
use super::{FILE_ROW, Input, Text, digest, forget_file, insert_claim, prep, sidecar};
use crate::layout::Kind;
use crate::model::Facts;
use crate::parse;
use rusqlite::{OptionalExtension, Transaction};

/// Remove the file's row of `tri`, whose words are worked out again from the
/// stored ID, title and body: FTS5 takes out what it is given, so they must
/// be the words that were put in.
pub(super) fn delete_trigrams(tx: &Transaction<'_>, path: &str) -> rusqlite::Result<()> {
    let stored = "SELECT n.row, n.id, n.title, f.c3 FROM names n \
                  LEFT JOIN fts_content f ON f.id = n.row WHERE n.path = ?1";
    let found: Option<(i64, String, Option<String>, Option<String>)> = tx
        .prepare_cached(stored)?
        .query_row([path], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()?;
    let Some((row, id, title, body)) = found else {
        let parsed = "SELECT 1 FROM files WHERE path = ?1 AND parse_status = 'ok'";
        return match tx.prepare_cached(parsed)?.exists([path])? {
            true => Err(crate::index::busy::missing_row("the table of names")),
            false => Ok(()),
        };
    };
    let body = body
        .ok_or(rusqlite::Error::QueryReturnedNoRows)
        .map_err(crate::index::search::missing)?;
    let grams = crate::index::grams::words(&[&id, title.as_deref().unwrap_or_default(), &body]);
    tx.prepare_cached("INSERT INTO tri(tri, rowid, grams) VALUES ('delete', ?1, ?2)")?
        .execute((row, &grams))?;
    Ok(())
}

pub(super) fn derive_file_mode(
    tx: &Transaction<'_>,
    input: Input,
    text: Option<bool>,
    row: Option<i64>,
    fresh: bool,
    gram_buf: &mut String,
) -> rusqlite::Result<bool> {
    let Input { path, kind, bytes } = input;
    let dig = digest(&bytes);
    let parse_fn = match text {
        Some(_) => parse::parse,
        None => parse::structure,
    };
    let (size, parsed) = match &bytes {
        Ok(b) => (b.len(), parse_fn(&path, kind, b)),
        Err(reason) => (0, Err(reason.clone())),
    };
    let (status, error, facts) = match parsed {
        Ok(facts) => ("ok", None, facts),
        Err(reason) => ("unreadable", Some(reason), Facts::default()),
    };
    let heading = facts.heading.clone().or_else(|| match &bytes {
        Ok(b) if status != "ok" && path.ends_with(".md") => {
            std::str::from_utf8(b).ok().and_then(parse::first_heading)
        }
        _ => None,
    });
    tx.prepare_cached(FILE_ROW)?.execute((
        &path,
        &dig,
        &size,
        &kind.as_str(),
        &status,
        &error,
        &heading,
    ))?;
    if sidecar::is_run_sidecar(&path) {
        let (sidecar_state, unreadable) = sidecar::parse_sidecar_state(&bytes);
        tx.prepare_cached("INSERT INTO run_sidecars VALUES (?1, ?2, ?3)")?
            .execute((&path, &sidecar_state, &unreadable))?;
    }
    if kind == Kind::Provenance && status == "ok" {
        crate::index::provenance::insert(tx, &path, &bytes)?;
    }
    match (status, text) {
        ("ok", _) => insert_facts(tx, &path, facts, (text, row, fresh), gram_buf),
        (_, Some(_)) if fresh => Ok(false),
        (_, Some(_)) => forget_file(tx, &path, row),
        (_, None) => Ok(false),
    }
}

fn insert_facts(
    tx: &Transaction<'_>,
    path: &str,
    mut facts: Facts,
    (text, row, fresh): (Option<bool>, Option<i64>, bool),
    gram_buf: &mut String,
) -> rusqlite::Result<bool> {
    let (source, title, summary) = match &facts.record {
        Some(record) => {
            insert_claim(tx, path, record)?;
            for (alias, origin) in &facts.aliases {
                tx.prepare_cached("INSERT OR IGNORE INTO claim_aliases VALUES (?1, ?2, ?3)")?
                    .execute((&path, &alias, &origin))?;
            }
            (
                record.id.clone(),
                record.title.clone(),
                record.summary.clone(),
            )
        }
        None => (format!("doc:{path}"), None, None),
    };
    let refs = std::mem::take(&mut facts.references);
    let (authored, candidates) = crate::index::mentions::apart(refs);
    if text.is_some() {
        if fresh {
            crate::index::refs::insert_fresh(tx, path, &authored)?;
        } else {
            crate::index::refs::replace(tx, path, &authored)?;
        }
    }
    prep::insert_sections_and_citations(tx, path, &facts, text.is_some())?;
    let Some(full_text) = text else {
        return Ok(false);
    };
    let text = Text {
        id: &source,
        title: title.as_deref(),
        summary: summary.as_deref(),
        body: &facts.body,
        path,
    };
    let row = text.insert_at_buf(tx, full_text, row, gram_buf)?;
    if fresh {
        crate::index::mentions::insert_fresh(tx, row, &candidates)?;
        Ok(!candidates.is_empty())
    } else {
        crate::index::mentions::replace(tx, row, &candidates)
    }
}
