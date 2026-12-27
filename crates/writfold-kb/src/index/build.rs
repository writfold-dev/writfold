//! Phase A (facts per file) and the full build: every file's facts, then
//! Phase B, in one transaction, inserted in path order.
use super::derive;
use super::schema::{DELETE_FILE, EXTRACTOR, SCHEMA, ddl};
use crate::layout::Kind;
use crate::model::{Facts, Record};
use crate::parse;
use rusqlite::{Connection, OptionalExtension, Transaction};
use sha2::{Digest, Sha256};

/// One input file: its root-relative path, kind, and bytes or the reason
/// they could not be read.
pub struct Input {
    pub path: String,
    pub kind: Kind,
    pub bytes: Result<Vec<u8>, String>,
}

/// The prepared statements a connection that writes files' rows keeps:
/// more than one file's rows are removed and written with. A connection
/// keeps 16 unless told. A record's file is written with 17 since
/// `mentions`, and a refresh removes a file's rows with a dozen more, so
/// each statement was prepared again for each file.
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
    conn.execute_batch(&ddl(full_text))?;
    let tx = conn.transaction()?;
    for input in inputs {
        derive_file(&tx, input, Some(full_text), None)?;
    }
    derive::phase_b(&tx)?;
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

/// Remove the Phase A rows of `path`, those of `refs` and `mentions`
/// aside, which are written where they differ. The row the file had in
/// `names`: its candidates stay under that number until [`renew_file`]
/// or [`forget_file`] has dealt with them.
pub fn delete_file(tx: &Transaction<'_>, path: &str) -> rusqlite::Result<Option<i64>> {
    let row = tx
        .prepare_cached("SELECT row FROM names WHERE path = ?1")?
        .query_row([path], |r| r.get(0))
        .optional()?;
    delete_trigrams(tx, path)?;
    super::forms::heads_drop(tx, path)?;
    for sql in DELETE_FILE {
        tx.prepare_cached(sql)?.execute([path])?;
    }
    Ok(row)
}

/// What is left of a file that is no input any more, after
/// [`delete_file`] gave `row`: its references and its candidates.
pub fn forget_file(tx: &Transaction<'_>, path: &str, row: Option<i64>) -> rusqlite::Result<bool> {
    super::refs::replace(tx, path, &[])?;
    match row {
        Some(row) => super::mentions::replace(tx, row, &[]),
        None => Ok(false),
    }
}

/// Remove the file's row of `tri`, whose words are worked out again from the
/// stored ID, title and body: FTS5 takes out what it is given, so they must
/// be the words that were put in. A row of `names` whose text is gone is
/// damage, and so is a parsed file with no row of `names`: its old words
/// and text would stay with nobody to say so.
fn delete_trigrams(tx: &Transaction<'_>, path: &str) -> rusqlite::Result<()> {
    let stored = "SELECT n.row, n.id, n.title, f.c3 FROM names n \
                  LEFT JOIN fts_content f ON f.id = n.row WHERE n.path = ?1";
    let found: Option<(i64, String, Option<String>, Option<String>)> = tx
        .prepare_cached(stored)?
        .query_row([path], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()?;
    let Some((row, id, title, body)) = found else {
        let parsed = "SELECT 1 FROM files WHERE path = ?1 AND parse_status = 'ok'";
        return match tx.prepare_cached(parsed)?.exists([path])? {
            true => Err(super::busy::missing_row("the table of names")),
            false => Ok(()),
        };
    };
    let body = body.ok_or(rusqlite::Error::QueryReturnedNoRows);
    let body = body.map_err(super::search::missing)?;
    let grams = super::grams::words(&[&id, title.as_deref().unwrap_or_default(), &body]);
    tx.prepare_cached("INSERT INTO tri(tri, rowid, grams) VALUES ('delete', ?1, ?2)")?
        .execute((row, &grams))?;
    Ok(())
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

/// Derive and insert every Phase A row of one file after [`delete_file`]
/// gave `row`: the file keeps that row, and its candidates are written
/// where they differ. Whether they differ.
pub fn renew_file(tx: &Transaction<'_>, input: Input, row: Option<i64>) -> rusqlite::Result<bool> {
    derive_file(tx, input, Some(true), row)
}

/// Derive and insert the rows of one file that the keys and a record's
/// facts are made from: its row of `files`, its claim and aliases, its
/// sections and citations. Its references and its text are left out,
/// and its text is not scanned for mentions: a hook's view of the index
/// covers neither ([`super::lens`], #1285), and they are what a large
/// file costs.
pub fn insert_structure(tx: &Transaction<'_>, input: Input) -> rusqlite::Result<()> {
    derive_file(tx, input, None, None).map(|_| ())
}

/// Phase A of one file. `text`: with full-text indexes or with plain
/// tables in their place; `None` leaves the references and the text out.
/// `row`: the row the file had in `names`. Whether its candidates are
/// others than those stored under that row.
fn derive_file(
    tx: &Transaction<'_>,
    input: Input,
    text: Option<bool>,
    row: Option<i64>,
) -> rusqlite::Result<bool> {
    // Here, since a build and a refresh both write each file through this.
    tx.set_prepared_statement_cache_capacity(STATEMENTS);
    let Input { path, kind, bytes } = input;
    let digest = digest(&bytes);
    let parse = match text {
        Some(_) => parse::parse,
        None => parse::structure,
    };
    let (size, parsed) = match &bytes {
        Ok(bytes) => (bytes.len(), parse(&path, kind, bytes)),
        Err(reason) => (0, Err(reason.clone())),
    };
    let (status, error, facts) = match parsed {
        Ok(facts) => ("ok", None, facts),
        Err(reason) => ("unreadable", Some(reason), Facts::default()),
    };
    // A README's title names its project even when the file is a plain
    // document (or could not be parsed as one).
    let heading = facts.heading.clone().or_else(|| match &bytes {
        Ok(bytes) if path.ends_with(".md") => std::str::from_utf8(bytes)
            .ok()
            .and_then(parse::first_heading),
        _ => None,
    });
    tx.prepare_cached(FILE_ROW)?.execute((
        &path,
        &digest,
        &size,
        &kind.as_str(),
        &status,
        &error,
        &heading,
    ))?;
    if is_run_sidecar(&path) {
        let (sidecar_state, unreadable) = parse_sidecar_state(&bytes);
        tx.prepare_cached("INSERT INTO run_sidecars VALUES (?1, ?2, ?3)")?
            .execute((&path, &sidecar_state, &unreadable))?;
    }
    match (status, text) {
        ("ok", _) => insert_facts(tx, &path, facts, (text, row)),
        (_, Some(_)) => forget_file(tx, &path, row),
        (_, None) => Ok(false),
    }
}

fn insert_facts(
    tx: &Transaction<'_>,
    path: &str,
    facts: Facts,
    (text, row): (Option<bool>, Option<i64>),
) -> rusqlite::Result<bool> {
    let mut source = format!("doc:{path}");
    let (mut title, mut summary) = (None, None);
    if let Some(record) = &facts.record {
        insert_claim(tx, path, record)?;
        source.clone_from(&record.id);
        title.clone_from(&record.title);
        summary.clone_from(&record.summary);
        for (alias, origin) in &facts.aliases {
            tx.prepare_cached("INSERT OR IGNORE INTO claim_aliases VALUES (?1, ?2, ?3)")?
                .execute((&path, &alias, &origin))?;
        }
    }
    let (authored, candidates) = super::mentions::apart(facts.references);
    if text.is_some() {
        super::refs::replace(tx, path, &authored)?;
    }
    for (ord, section) in facts.sections.iter().enumerate() {
        tx.prepare_cached("INSERT INTO sections VALUES (?1, ?2, ?3, ?4, ?5)")?
            .execute((&path, &ord, &section.name, &section.first, &section.last))?;
    }
    // A hook's view covers the sections and not what `find` reads of them.
    if text.is_some() {
        let names = facts.sections.iter().map(|section| section.name.as_str());
        super::forms::heads_put(tx, path, names)?;
    }
    for (ord, c) in facts.citations.iter().enumerate() {
        tx.prepare_cached(
            "INSERT INTO citations VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
        )?
        .execute(&[&path as &dyn rusqlite::ToSql, &ord, &c.line, &c.kind, &c.repo, &c.rev, &c.path, &c.first, &c.last, &c.blob, &c.span, &c.seen, &c.ttl, &c.state, &c.marked, &c.illustrative, &c.complete, &c.malformed, &c.fields, &c.raw][..])?;
    }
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
    let row = text.insert_at(tx, full_text, row)?;
    super::mentions::replace(tx, row, &candidates)
}

/// Whether `path` is `runs/<id>/writfold-run.json`.
fn is_run_sidecar(path: &str) -> bool {
    let mut parts = path.split('/');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some("runs"), Some(run), Some(file), None)
            if !run.is_empty() && file == crate::layout::SIDECAR
    )
}

/// Extract the sidecar's `state` word and readability for `run_sidecars` (#1781).
fn parse_sidecar_state(bytes: &Result<Vec<u8>, String>) -> (Option<String>, i64) {
    let Ok(raw) = bytes else {
        return (None, 1);
    };
    let Ok(text) = std::str::from_utf8(raw) else {
        return (None, 1);
    };
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(serde_json::Value::Object(map)) => match map.get("state") {
            None => (None, 0),
            Some(serde_json::Value::String(word)) => (Some(word.clone()), 0),
            Some(_) => (None, 1),
        },
        _ => (None, 1),
    }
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
    /// Insert the file's row into `fts` and `names` and, with `full_text`,
    /// its trigrams into `tri`, all under one rowid that no file has.
    pub fn insert(&self, conn: &Connection, full_text: bool) -> rusqlite::Result<()> {
        self.insert_at(conn, full_text, None).map(|_| ())
    }

    /// [`Self::insert`] under the row the file had, if it had one; the row.
    ///
    /// This is where a file gets its number, and `mentions` names the file
    /// by it. So a file that is derived again keeps the number: its
    /// candidates then stay where they are and only the differences are
    /// written. A number is given up only with the candidates under it
    /// ([`forget_file`]). `index verify` finds a candidate whose number no
    /// file has.
    pub fn insert_at(
        &self,
        conn: &Connection,
        full_text: bool,
        row: Option<i64>,
    ) -> rusqlite::Result<i64> {
        let insert = "INSERT INTO fts(rowid, id, title, summary, body, path) \
                      VALUES (?1, ?2, ?3, ?4, ?5, ?6)";
        let values = (row, self.id, self.title, self.summary, self.body, self.path);
        conn.prepare_cached(insert)?.execute(values)?;
        let row = conn.last_insert_rowid();
        if full_text {
            let title = self.title.unwrap_or_default();
            let grams = super::grams::words(&[self.id, title, self.body]);
            conn.prepare_cached("INSERT INTO tri(rowid, grams) VALUES (?1, ?2)")?
                .execute((row, &grams))?;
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
