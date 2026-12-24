//! The rows of `refs` for one file, written where they differ (#1247).
//!
//! A row keeps its rowid while its relation, token and citation number stay
//! the same. The index on `token` points to rowids, so it is written only for
//! rows that come or go; a row whose line or place in the file moved is
//! updated where it is.
use crate::model::Reference;
use rusqlite::Transaction;
use std::collections::{BTreeMap, VecDeque};

/// The relation, token and citation number of a row.
type Identity = (String, String, Option<u32>);

struct Stored {
    row: i64,
    ord: usize,
    line: u32,
    src: String,
    origin: String,
    status: String,
}

/// The stored rows of `path`, those of one identity in file order.
fn stored(
    tx: &Transaction<'_>,
    path: &str,
) -> rusqlite::Result<BTreeMap<Identity, VecDeque<Stored>>> {
    let sql = "SELECT rowid, ord, line, src, origin, status, rel, token, cite_ord \
               FROM refs WHERE path = ?1 ORDER BY ord";
    let mut statement = tx.prepare_cached(sql)?;
    let mut rows = statement.query([path])?;
    let mut found: BTreeMap<Identity, VecDeque<Stored>> = BTreeMap::new();
    while let Some(r) = rows.next()? {
        let identity = (r.get(6)?, r.get(7)?, r.get(8)?);
        found.entry(identity).or_default().push_back(Stored {
            row: r.get(0)?,
            ord: r.get(1)?,
            line: r.get(2)?,
            src: r.get(3)?,
            origin: r.get(4)?,
            status: r.get(5)?,
        });
    }
    Ok(found)
}

/// Make the rows of `path` those of `references`, in their order.
pub fn replace(tx: &Transaction<'_>, path: &str, references: &[Reference]) -> rusqlite::Result<()> {
    let mut held = stored(tx, path)?;
    let (mut moved, mut new) = (Vec::new(), Vec::new());
    for (ord, r) in references.iter().enumerate() {
        let identity = (r.rel.clone(), r.token.clone(), r.cite);
        match held.get_mut(&identity).and_then(VecDeque::pop_front) {
            Some(was)
                if was.ord == ord
                    && was.line == r.line
                    && was.src == r.src
                    && was.origin == r.origin
                    && was.status == r.status => {}
            Some(was) => moved.push((was.row, was.ord != ord, ord, r)),
            None => new.push((ord, r)),
        }
    }
    let mut delete = tx.prepare_cached("DELETE FROM refs WHERE rowid = ?1")?;
    for gone in held.values().flatten() {
        delete.execute([gone.row])?;
    }
    // `(path, ord)` is a key: the rows that change place leave theirs for
    // numbers no row holds before any takes its new one.
    let mut aside = tx.prepare_cached("UPDATE refs SET ord = -1 - ord WHERE rowid = ?1")?;
    for (row, _, _, _) in moved.iter().filter(|(_, shifts, _, _)| *shifts) {
        aside.execute([row])?;
    }
    let mut update = tx.prepare_cached(
        "UPDATE refs SET ord = ?1, line = ?2, src = ?3, origin = ?4, status = ?5 \
         WHERE rowid = ?6",
    )?;
    for (row, _, ord, r) in &moved {
        update.execute((ord, r.line, &r.src, r.origin, &r.status, row))?;
    }
    let mut insert =
        tx.prepare_cached("INSERT INTO refs VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?;
    for (ord, r) in new {
        insert.execute((
            path, r.line, ord, &r.src, &r.rel, &r.token, r.origin, &r.status, r.cite,
        ))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
