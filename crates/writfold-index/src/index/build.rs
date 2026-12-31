//! Phase A (facts per file) and the full build: every file's facts, then
//! Phase B, in one transaction, inserted in path order.
use super::derive;
#[path = "build_prep.rs"]
mod prep;
#[path = "build_rows.rs"]
mod rows;
#[path = "build_sidecar.rs"]
mod sidecar;
use super::schema::{DELETE_FILE, EXTRACTOR, INDEXES_PHASE_B, INDEXES_POST, SCHEMA, ddl_tables};
use crate::layout::Kind;
use crate::model::Record;
use rusqlite::{Connection, OptionalExtension, Transaction};
use sha2::{Digest, Sha256};

/// One input file: its root-relative path, kind, and bytes or the reason
/// they could not be read.
pub struct Input {
    pub path: String,
    pub kind: Kind,
    pub bytes: Result<Vec<u8>, String>,
}

const STATEMENTS: usize = 64;
const FILE_ROW: &str = "INSERT INTO files VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";

/// Create the schema and derive every table from `inputs` (sorted by path).
/// Without `full_text`, `fts` is a plain table of the same columns and
/// there is no `tri`.
pub fn build(
    conn: &mut Connection,
    inputs: impl IntoIterator<Item = Input>,
    meta: &[(&str, String)],
    full_text: bool,
) -> rusqlite::Result<()> {
    conn.execute_batch(&ddl_tables(full_text))?;
    if full_text {
        conn.execute_batch(
            "INSERT INTO tri(tri, rank) VALUES ('automerge', 0);
             INSERT INTO tri(tri, rank) VALUES ('crisismerge', 1000);
             INSERT INTO tri(tri, rank) VALUES ('pgsz', 4000);
             INSERT INTO fts(fts, rank) VALUES ('automerge', 0);
             INSERT INTO fts(fts, rank) VALUES ('crisismerge', 1000);
             INSERT INTO fts(fts, rank) VALUES ('pgsz', 4000);",
        )?;
    }
    let tx = conn.transaction()?;
    tx.set_prepared_statement_cache_capacity(STATEMENTS);
    let mut iter = inputs.into_iter();
    let first: Vec<Input> = iter.by_ref().take(prep::SMALL_THRESHOLD).collect();
    if first.len() < prep::SMALL_THRESHOLD {
        let mut gram_buf = String::new();
        for input in first {
            rows::derive_file_mode(&tx, input, Some(full_text), None, true, &mut gram_buf)?;
        }
    } else {
        prep::run_pipeline(&tx, first, &mut iter, full_text)?;
    }
    if full_text {
        tx.execute_batch(
            "INSERT INTO tri(tri, rank) VALUES ('automerge', 4);
             INSERT INTO tri(tri, rank) VALUES ('crisismerge', 16);
             INSERT INTO fts(fts, rank) VALUES ('automerge', 4);
             INSERT INTO fts(fts, rank) VALUES ('crisismerge', 16);",
        )?;
    }
    tx.execute_batch(INDEXES_PHASE_B)?;
    derive::phase_b(&tx)?;
    tx.execute_batch(INDEXES_POST)?;
    let mut statement = tx.prepare("INSERT INTO meta(key, value) VALUES (?1, ?2)")?;
    for (key, value) in [("schema", SCHEMA), ("extractor", EXTRACTOR)] {
        statement.execute((&key, &value))?;
    }
    for (key, value) in meta {
        statement.execute((&key, &value))?;
    }
    drop(statement);
    tx.commit()
}

/// Remove the Phase A rows of `path`, those of `refs` and `mentions` aside.
pub fn delete_file(tx: &Transaction<'_>, path: &str) -> rusqlite::Result<Option<i64>> {
    let row = tx
        .prepare_cached("SELECT row FROM names WHERE path = ?1")?
        .query_row([path], |r| r.get(0))
        .optional()?;
    rows::delete_trigrams(tx, path)?;
    super::forms::heads_drop(tx, path)?;
    for sql in DELETE_FILE {
        tx.prepare_cached(sql)?.execute([path])?;
    }
    Ok(row)
}

/// Remove references and candidates of a path that is no longer an input.
pub fn forget_file(tx: &Transaction<'_>, path: &str, row: Option<i64>) -> rusqlite::Result<bool> {
    super::refs::replace(tx, path, &[])?;
    match row {
        Some(row) => super::mentions::replace(tx, row, &[]),
        None => Ok(false),
    }
}

/// The content digest stored for a file (empty when it could not be read).
pub fn digest(bytes: &Result<Vec<u8>, String>) -> Vec<u8> {
    bytes
        .as_ref()
        .map(|b| Sha256::digest(b).to_vec())
        .unwrap_or_default()
}

/// Derive and insert every Phase A row of one file that has none.
pub fn insert_file(tx: &Transaction<'_>, input: Input) -> rusqlite::Result<()> {
    derive_file(tx, input, Some(true), None).map(|_| ())
}

/// Derive and insert every Phase A row of one file after [`delete_file`].
pub fn renew_file(tx: &Transaction<'_>, input: Input, row: Option<i64>) -> rusqlite::Result<bool> {
    derive_file(tx, input, Some(true), row)
}

/// Derive and insert only structural rows (no references or full-text, #1285).
pub fn insert_structure(tx: &Transaction<'_>, input: Input) -> rusqlite::Result<()> {
    derive_file(tx, input, None, None).map(|_| ())
}

fn derive_file(
    tx: &Transaction<'_>,
    input: Input,
    text: Option<bool>,
    row: Option<i64>,
) -> rusqlite::Result<bool> {
    tx.set_prepared_statement_cache_capacity(STATEMENTS);
    let mut gram_buf = String::new();
    rows::derive_file_mode(tx, input, text, row, false, &mut gram_buf)
}

/// What the full-text tables and `names` hold of one file.
pub struct Text<'a> {
    pub id: &'a str,
    pub title: Option<&'a str>,
    pub summary: Option<&'a str>,
    pub body: &'a str,
    pub path: &'a str,
}

impl Text<'_> {
    /// Insert the file's row into `fts`, `names`, and (with `full_text`) `tri`.
    pub fn insert(&self, conn: &Connection, full_text: bool) -> rusqlite::Result<()> {
        self.insert_at(conn, full_text, None).map(|_| ())
    }

    /// [`Self::insert`] under the row the file had, if it had one; returns rowid.
    pub fn insert_at(
        &self,
        conn: &Connection,
        full_text: bool,
        row: Option<i64>,
    ) -> rusqlite::Result<i64> {
        let mut gram_buf = String::new();
        self.insert_at_buf(conn, full_text, row, &mut gram_buf)
    }

    pub(super) fn insert_at_buf(
        &self,
        conn: &Connection,
        full_text: bool,
        row: Option<i64>,
        gram_buf: &mut String,
    ) -> rusqlite::Result<i64> {
        let insert = "INSERT INTO fts(rowid, id, title, summary, body, path) \
                      VALUES (?1, ?2, ?3, ?4, ?5, ?6)";
        let values = (row, self.id, self.title, self.summary, self.body, self.path);
        conn.prepare_cached(insert)?.execute(values)?;
        let row = conn.last_insert_rowid();
        if full_text {
            let title = self.title.unwrap_or_default();
            super::grams::words_into(&[self.id, title, self.body], gram_buf);
            conn.prepare_cached("INSERT INTO tri(rowid, grams) VALUES (?1, ?2)")?
                .execute((row, gram_buf.as_str()))?;
        }
        conn.prepare_cached("INSERT INTO names VALUES (?1, ?2, ?3, ?4)")?
            .execute((row, self.path, self.id, self.title))?;
        Ok(row)
    }
}

/// The record this file claims; Phase B decides whether it wins its ID.
fn insert_claim(tx: &Transaction<'_>, path: &str, r: &Record) -> rusqlite::Result<()> {
    let kind = r.kind.map_or("doc", Kind::as_str);
    tx.prepare_cached("INSERT INTO claims VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)")?
        .execute((
            &path, &r.id, &kind, &r.line, &r.title, &r.status, &r.project, &r.created, &r.updated,
            &r.summary, &r.extra,
        ))?;
    Ok(())
}

// Not in a `build/` directory, which `.gitignore` leaves out.
#[cfg(test)]
#[path = "build_tests.rs"]
mod tests;
