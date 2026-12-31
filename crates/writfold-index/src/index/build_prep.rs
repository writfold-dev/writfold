//! Bounded parallel Phase A preparation for fresh index builds (#945).
//!
//! Keeps memory O(1) by capping each batch at [`BATCH_FILES`] files or
//! [`BATCH_BYTES`] bytes and double-buffering one batch ahead while SQLite
//! inserts the current batch in exact input order.
use super::sidecar;
use super::{FILE_ROW, Input, digest, insert_claim};
use crate::layout::Kind;
use crate::model::{Facts, Reference};
use crate::parse;
use rusqlite::Transaction;

pub(super) const SMALL_THRESHOLD: usize = 16;
const BATCH_FILES: usize = 32;
const BATCH_BYTES: usize = 2 << 20;

pub(super) struct Prepared {
    path: String,
    kind: Kind,
    digest: Vec<u8>,
    size: usize,
    status: &'static str,
    error: Option<String>,
    heading: Option<String>,
    sidecar: Option<(Option<String>, i64)>,
    provenance_bytes: Option<Result<Vec<u8>, String>>,
    facts: Facts,
    authored: Vec<Reference>,
    candidates: Vec<(String, u32)>,
    grams: Option<String>,
}

fn prepare_one(input: Input, full_text: bool) -> Prepared {
    let Input { path, kind, bytes } = input;
    let dig = digest(&bytes);
    let (size, parsed) = match &bytes {
        Ok(b) => (b.len(), parse::parse(&path, kind, b)),
        Err(reason) => (0, Err(reason.clone())),
    };
    let (status, error, mut facts) = match parsed {
        Ok(facts) => ("ok", None, facts),
        Err(reason) => ("unreadable", Some(reason), Facts::default()),
    };
    let heading = facts.heading.take().or_else(|| match &bytes {
        Ok(b) if status != "ok" && path.ends_with(".md") => {
            std::str::from_utf8(b).ok().and_then(parse::first_heading)
        }
        _ => None,
    });
    let sidecar = sidecar::is_run_sidecar(&path).then(|| sidecar::parse_sidecar_state(&bytes));
    let provenance_bytes = (kind == Kind::Provenance && status == "ok").then_some(bytes);
    let (authored, candidates, grams) = if status == "ok" {
        let refs = std::mem::take(&mut facts.references);
        let (authored, candidates) = crate::index::mentions::apart(refs);
        let grams = full_text.then(|| {
            let source = facts
                .record
                .as_ref()
                .map_or_else(|| format!("doc:{path}"), |r| r.id.clone());
            let title = facts
                .record
                .as_ref()
                .and_then(|r| r.title.as_deref())
                .unwrap_or_default();
            crate::index::grams::words(&[&source, title, &facts.body])
        });
        (authored, candidates, grams)
    } else {
        (Vec::new(), Vec::new(), None)
    };
    Prepared {
        path,
        kind,
        digest: dig,
        size,
        status,
        error,
        heading,
        sidecar,
        provenance_bytes,
        facts,
        authored,
        candidates,
        grams,
    }
}

fn prepare_batch(batch: Vec<Input>, full_text: bool, workers: usize) -> Vec<Prepared> {
    if batch.len() < 4 || workers <= 1 {
        return batch
            .into_iter()
            .map(|inp| prepare_one(inp, full_text))
            .collect();
    }
    let chunk_len = batch.len().div_ceil(workers);
    let mut slots: Vec<Option<Input>> = batch.into_iter().map(Some).collect();
    let mut results: Vec<Option<Prepared>> = (0..slots.len()).map(|_| None).collect();
    std::thread::scope(|s| {
        for (in_chunk, out_chunk) in slots
            .chunks_mut(chunk_len)
            .zip(results.chunks_mut(chunk_len))
        {
            s.spawn(move || {
                for (slot, out) in in_chunk.iter_mut().zip(out_chunk.iter_mut()) {
                    if let Some(inp) = slot.take() {
                        *out = Some(prepare_one(inp, full_text));
                    }
                }
            });
        }
    });
    results.into_iter().flatten().collect()
}

fn pull_batch(iter: &mut impl Iterator<Item = Input>) -> Vec<Input> {
    let mut batch = Vec::with_capacity(BATCH_FILES);
    let mut bytes = 0usize;
    for inp in iter.by_ref() {
        bytes = bytes.saturating_add(inp.bytes.as_ref().map_or(0, Vec::len));
        batch.push(inp);
        if batch.len() >= BATCH_FILES || bytes >= BATCH_BYTES {
            break;
        }
    }
    batch
}

fn insert_prepared(tx: &Transaction<'_>, p: Prepared, full_text: bool) -> rusqlite::Result<()> {
    tx.prepare_cached(FILE_ROW)?.execute((
        &p.path,
        &p.digest,
        &p.size,
        &p.kind.as_str(),
        &p.status,
        &p.error,
        &p.heading,
    ))?;
    if let Some((sidecar_state, unreadable)) = p.sidecar {
        tx.prepare_cached("INSERT INTO run_sidecars VALUES (?1, ?2, ?3)")?
            .execute((&p.path, &sidecar_state, &unreadable))?;
    }
    if let Some(bytes) = p.provenance_bytes {
        crate::index::provenance::insert(tx, &p.path, &bytes)?;
    }
    if p.status != "ok" {
        return Ok(());
    }
    let (source, title, summary) = match &p.facts.record {
        Some(record) => {
            insert_claim(tx, &p.path, record)?;
            for (alias, origin) in &p.facts.aliases {
                tx.prepare_cached("INSERT OR IGNORE INTO claim_aliases VALUES (?1, ?2, ?3)")?
                    .execute((&p.path, &alias, &origin))?;
            }
            (
                record.id.clone(),
                record.title.clone(),
                record.summary.clone(),
            )
        }
        None => (format!("doc:{}", p.path), None, None),
    };
    crate::index::refs::insert_fresh(tx, &p.path, &p.authored)?;
    insert_sections_and_citations(tx, &p.path, &p.facts, true)?;
    tx.prepare_cached(
        "INSERT INTO fts(rowid, id, title, summary, body, path) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute((
        None::<i64>,
        &source,
        &title,
        &summary,
        &p.facts.body,
        &p.path,
    ))?;
    let row = tx.last_insert_rowid();
    if full_text && let Some(grams) = p.grams {
        tx.prepare_cached("INSERT INTO tri(rowid, grams) VALUES (?1, ?2)")?
            .execute((row, &grams))?;
    }
    tx.prepare_cached("INSERT INTO names VALUES (?1, ?2, ?3, ?4)")?
        .execute((row, &p.path, &source, &title))?;
    crate::index::mentions::insert_fresh(tx, row, &p.candidates)
}

pub(super) fn insert_sections_and_citations(
    tx: &Transaction<'_>,
    path: &str,
    facts: &Facts,
    with_heads: bool,
) -> rusqlite::Result<()> {
    if !facts.sections.is_empty() {
        let mut sec_stmt = tx.prepare_cached("INSERT INTO sections VALUES (?1, ?2, ?3, ?4, ?5)")?;
        for (ord, section) in facts.sections.iter().enumerate() {
            sec_stmt.execute((&path, &ord, &section.name, &section.first, &section.last))?;
        }
        if with_heads {
            let names = facts.sections.iter().map(|section| section.name.as_str());
            crate::index::forms::heads_put(tx, path, names)?;
        }
    }
    if !facts.citations.is_empty() {
        let mut cite_stmt = tx.prepare_cached(
            "INSERT INTO citations VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
        )?;
        for (ord, c) in facts.citations.iter().enumerate() {
            cite_stmt.execute(
                &[
                    &path as &dyn rusqlite::ToSql,
                    &ord,
                    &c.line,
                    &c.kind,
                    &c.repo,
                    &c.rev,
                    &c.path,
                    &c.first,
                    &c.last,
                    &c.blob,
                    &c.span,
                    &c.seen,
                    &c.ttl,
                    &c.state,
                    &c.marked,
                    &c.illustrative,
                    &c.complete,
                    &c.malformed,
                    &c.fields,
                    &c.raw,
                ][..],
            )?;
        }
    }
    Ok(())
}

fn insert_batch(
    tx: &Transaction<'_>,
    prepared: Vec<Prepared>,
    full_text: bool,
) -> rusqlite::Result<()> {
    for p in prepared {
        insert_prepared(tx, p, full_text)?;
    }
    Ok(())
}

fn prep_worker(
    raw_rx: std::sync::mpsc::Receiver<Vec<Input>>,
    done_tx: std::sync::mpsc::SyncSender<Vec<Prepared>>,
    full_text: bool,
    workers: usize,
) {
    while let Ok(batch) = raw_rx.recv() {
        let prepared = prepare_batch(batch, full_text, workers);
        if done_tx.send(prepared).is_err() {
            break;
        }
    }
}

fn pump_batches(
    tx: &Transaction<'_>,
    first: Vec<Input>,
    iter: &mut impl Iterator<Item = Input>,
    full_text: bool,
    raw_tx: std::sync::mpsc::SyncSender<Vec<Input>>,
    done_rx: std::sync::mpsc::Receiver<Vec<Prepared>>,
) -> rusqlite::Result<()> {
    let mut in_flight = usize::from(raw_tx.send(first).is_ok());
    loop {
        let next_batch = pull_batch(iter);
        if next_batch.is_empty() {
            break;
        }
        if in_flight > 0 {
            let Ok(prepared) = done_rx.recv() else {
                break;
            };
            in_flight -= 1;
            insert_batch(tx, prepared, full_text)?;
        }
        if raw_tx.send(next_batch).is_ok() {
            in_flight += 1;
        }
    }
    drop(raw_tx);
    while in_flight > 0 {
        let Ok(prepared) = done_rx.recv() else {
            break;
        };
        in_flight -= 1;
        insert_batch(tx, prepared, full_text)?;
    }
    Ok(())
}

/// Prepare and insert `first` followed by all remaining items of `iter` into
/// `tx` using a double-buffered bounded worker pipeline.
pub(super) fn run_pipeline(
    tx: &Transaction<'_>,
    first: Vec<Input>,
    iter: &mut impl Iterator<Item = Input>,
    full_text: bool,
) -> rusqlite::Result<()> {
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 4));
    let (raw_tx, raw_rx) = std::sync::mpsc::sync_channel::<Vec<Input>>(1);
    let (done_tx, done_rx) = std::sync::mpsc::sync_channel::<Vec<Prepared>>(1);
    std::thread::scope(|s| {
        s.spawn(move || prep_worker(raw_rx, done_tx, full_text, workers));
        pump_batches(tx, first, iter, full_text, raw_tx, done_rx)
    })
}
