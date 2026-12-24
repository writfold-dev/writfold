//! The two full-text tables (#1209), without a write to the live index.
//!
//! Both are read from a copy of the live index ([`copy_of`]), so nothing
//! here holds or writes the live one. Each is checked there by FTS5's
//! `integrity-check`. `tri` keeps no text, so its check walks the index's
//! structure alone; its entries are compared with the rebuild's, document
//! by document.
use crate::error::Result;
use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, ErrorCode, OptionalExtension};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// The trigram index of the live index against the rebuild's.
#[derive(Clone, Debug, Default)]
pub struct Trigram {
    pub documents: usize,
    pub entries: u64,
    /// The first document that differs, or what the structure check said.
    pub difference: Option<String>,
}

/// What a damaged database says; every other error is the caller's, so a
/// full disk or a busy index is never read as a finding or as a pass.
fn damage(error: rusqlite::Error) -> Result<String> {
    match error.sqlite_error_code() == Some(ErrorCode::DatabaseCorrupt) {
        true => Ok(error.to_string()),
        false => Err(error.into()),
    }
}

/// A scratch database at `path`, unlinked as soon as it is open: no error,
/// stop or kill leaves it behind, and its space goes with the connection.
/// (A kill between the two calls leaves a file the sweep knows.)
pub fn scratch(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF; CREATE TABLE made(x)",
    )?;
    std::fs::remove_file(path)?;
    Ok(conn)
}

/// A copy, at the scratch `path`, of the database `index` reads: every
/// page, by SQLite's online backup, within the caller's read transaction.
/// Not a file copy: closing a second descriptor of the live file would drop
/// every POSIX lock this process holds on it. Anything short of the whole
/// database is an error.
pub fn copy_of(index: &Connection, path: &Path) -> Result<Connection> {
    let mut into = scratch(path)?;
    let step = Backup::new(index, &mut into)?.step(-1)?;
    match step == StepResult::Done {
        true => Ok(into),
        false => {
            let why = format!("the index could not be copied: {step:?}");
            Err(std::io::Error::other(why).into())
        }
    }
}

/// FTS5's `integrity-check` of `table` in `conn`, a copy of the index.
/// `Some` says what is damaged.
pub fn checked(conn: &Connection, table: &str) -> Result<Option<String>> {
    let check = format!("INSERT INTO {table}({table}) VALUES ('integrity-check')");
    match conn.execute_batch(&check) {
        Ok(()) => Ok(None),
        Err(error) => damage(error).map(Some),
    }
}

/// A document's entries and size in `tri`.
#[derive(Default, PartialEq, Eq)]
struct Document {
    /// The sum of SHA-256 of each of its terms, so neither the order of the
    /// rows nor the layout of the segments matters.
    terms: [u64; 4],
    size: Option<Vec<u8>>,
}

/// Every document of one side's `tri` by path, the totals record, and the
/// number of entries. A row no path claims is named by its number.
struct Entries {
    documents: BTreeMap<String, Document>,
    totals: Option<Vec<u8>>,
    entries: u64,
}

fn words(term: &[u8]) -> [u64; 4] {
    let mut words = [0; 4];
    let digest = Sha256::digest(term);
    for (word, bytes) in words.iter_mut().zip(digest.as_chunks::<8>().0) {
        *word = u64::from_be_bytes(*bytes);
    }
    words
}

/// One pass over the index's `(term, document)` rows, which come in term
/// order, so a term is hashed once. Returns the sums by row number.
fn sums(conn: &Connection) -> rusqlite::Result<(HashMap<i64, [u64; 4]>, u64)> {
    conn.execute_batch(
        "DROP TABLE IF EXISTS temp.tri_entries; \
         CREATE VIRTUAL TABLE temp.tri_entries USING fts5vocab(main, 'tri', 'instance')",
    )?;
    let mut statement = conn.prepare("SELECT term, doc FROM temp.tri_entries")?;
    let mut rows = statement.query([])?;
    let mut sums = HashMap::<i64, [u64; 4]>::new();
    let (mut term, mut hash, mut entries) = (Vec::new(), words(&[]), 0u64);
    while let Some(row) = rows.next()? {
        let next = row.get_ref(0)?.as_bytes()?;
        if next != term.as_slice() {
            term.clear();
            term.extend_from_slice(next);
            hash = words(&term);
        }
        let sum = sums.entry(row.get(1)?).or_default();
        for (total, word) in sum.iter_mut().zip(hash) {
            // A sum modulo 2^64 is the digest: wrapping is intended.
            *total = total.wrapping_add(word);
        }
        // Counts rows read, far below u64::MAX.
        entries = entries.saturating_add(1);
    }
    Ok((sums, entries))
}

/// A value's bytes, whatever a damaged row declares them to be.
fn bytes(row: &rusqlite::Row<'_>, column: usize) -> rusqlite::Result<Vec<u8>> {
    Ok(row
        .get_ref(column)?
        .as_bytes_or_null()?
        .unwrap_or_default()
        .to_vec())
}

fn entries(conn: &Connection) -> rusqlite::Result<Entries> {
    let mut paths = HashMap::<i64, String>::new();
    let mut documents = BTreeMap::<String, Document>::new();
    let mut statement = conn.prepare("SELECT row, path FROM names")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let path: String = row.get(1)?;
        documents.insert(path.clone(), Document::default());
        paths.insert(row.get(0)?, path);
    }
    let name = |row: i64| {
        paths
            .get(&row)
            .cloned()
            .unwrap_or_else(|| format!("row {row}"))
    };
    let (sums, count) = sums(conn)?;
    for (row, terms) in sums {
        documents.entry(name(row)).or_default().terms = terms;
    }
    let mut statement = conn.prepare("SELECT id, sz FROM tri_docsize")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        documents.entry(name(row.get(0)?)).or_default().size = Some(bytes(row, 1)?);
    }
    let totals = conn
        .query_row("SELECT block FROM tri_data WHERE id = 1", [], |r| {
            bytes(r, 0)
        })
        .optional()?;
    Ok(Entries {
        documents,
        totals,
        entries: count,
    })
}

/// The first document, in path order, that the two sides do not hold alike.
fn first_difference(ours: &Entries, theirs: &Entries) -> Option<String> {
    let differs = |from: &Entries, other: &Entries| {
        from.documents
            .iter()
            .find(|(path, document)| other.documents.get(*path) != Some(*document))
            .map(|(path, _)| path.clone())
    };
    let first = [differs(ours, theirs), differs(theirs, ours)];
    first
        .into_iter()
        .flatten()
        .min()
        .or_else(|| (ours.totals != theirs.totals).then(|| "the totals record".to_owned()))
}

/// Check the structure of `tri` in `index`, a copy of the live index (the
/// check is an `INSERT`, and it tokenizes nothing: `tri` keeps no text),
/// then compare its entries with the rebuild's.
pub fn trigram(index: &Connection, rebuilt: &Connection) -> Result<Trigram> {
    if let Some(damage) = checked(index, "tri")? {
        return Ok(Trigram {
            difference: Some(damage),
            ..Trigram::default()
        });
    }
    let ours = match entries(index) {
        Ok(ours) => ours,
        Err(error) => {
            return Ok(Trigram {
                difference: Some(damage(error)?),
                ..Trigram::default()
            });
        }
    };
    let theirs = entries(rebuilt)?;
    Ok(Trigram {
        documents: ours.documents.len(),
        entries: ours.entries,
        difference: first_difference(&ours, &theirs),
    })
}

#[cfg(test)]
mod tests;
