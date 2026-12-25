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
        derive_file(&tx, input, Some(full_text))?;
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

/// Remove the Phase A rows of `path`, those of `refs` aside.
pub fn delete_file(tx: &Transaction<'_>, path: &str) -> rusqlite::Result<()> {
    delete_trigrams(tx, path)?;
    super::forms::heads_drop(tx, path)?;
    for sql in DELETE_FILE {
        tx.prepare_cached(sql)?.execute([path])?;
    }
    Ok(())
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

/// Derive and insert every Phase A row of one file.
pub fn insert_file(tx: &Transaction<'_>, input: Input) -> rusqlite::Result<()> {
    derive_file(tx, input, Some(true))
}

/// Derive and insert the rows of one file that the keys and a record's
/// facts are made from: its row of `files`, its claim and aliases, its
/// sections and citations. Its references and its text are left out,
/// and its text is not scanned for mentions: a hook's view of the index
/// covers neither ([`super::lens`], #1285), and they are what a large
/// file costs.
pub fn insert_structure(tx: &Transaction<'_>, input: Input) -> rusqlite::Result<()> {
    derive_file(tx, input, None)
}

/// Phase A of one file. `text`: with full-text indexes or with plain
/// tables in their place; `None` leaves the references and the text out.
fn derive_file(tx: &Transaction<'_>, input: Input, text: Option<bool>) -> rusqlite::Result<()> {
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
    tx.prepare_cached("INSERT INTO files VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
        .execute((
            &path,
            &digest,
            &size,
            &kind.as_str(),
            &status,
            &error,
            &heading,
        ))?;
    match (status, text) {
        ("ok", _) => insert_facts(tx, &path, facts, text)?,
        (_, Some(_)) => super::refs::replace(tx, &path, &[])?,
        (_, None) => {}
    }
    Ok(())
}

fn insert_facts(
    tx: &Transaction<'_>,
    path: &str,
    facts: Facts,
    text: Option<bool>,
) -> rusqlite::Result<()> {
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
    if text.is_some() {
        super::refs::replace(tx, path, &facts.references)?;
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
        return Ok(());
    };
    let text = Text {
        id: &source,
        title: title.as_deref(),
        summary: summary.as_deref(),
        body: &facts.body,
        path,
    };
    text.insert(tx, full_text)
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
    /// its trigrams into `tri`, all under one rowid.
    pub fn insert(&self, conn: &Connection, full_text: bool) -> rusqlite::Result<()> {
        conn.prepare_cached("INSERT INTO fts VALUES (?1, ?2, ?3, ?4, ?5)")?
            .execute((self.id, self.title, self.summary, self.body, self.path))?;
        let row = conn.last_insert_rowid();
        if full_text {
            let title = self.title.unwrap_or_default();
            let grams = super::grams::words(&[self.id, title, self.body]);
            conn.prepare_cached("INSERT INTO tri(rowid, grams) VALUES (?1, ?2)")?
                .execute((row, &grams))?;
        }
        conn.prepare_cached("INSERT INTO names VALUES (?1, ?2, ?3, ?4)")?
            .execute((row, self.path, self.id, self.title))?;
        Ok(())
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
