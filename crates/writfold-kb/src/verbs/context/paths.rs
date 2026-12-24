//! The paths of the files that hold an ID, read without their text (#1252).
use crate::error::Result;
use rusqlite::Connection;
use std::collections::BTreeSet;

/// The paths under `runs/` of the files that hold `phrase`, in order: what
/// `SELECT DISTINCT path FROM fts WHERE fts MATCH ?1 AND path LIKE 'runs/%'
/// ORDER BY path` gave.
///
/// That statement loaded the whole text of every file that holds the phrase
/// to test its path: FTS5 loads every column of a row it returns (#1231, #1252).
/// So the match is asked for rowids alone, which reads no row, and the
/// paths come from `text_rows`, which has each file's path once. A matched
/// row that `text_rows` does not hold is damage, as it was when FTS5 read
/// the row itself; nothing is answered from the rows that are left.
pub(super) fn mentioning(conn: &Connection, phrase: &str) -> Result<Vec<String>> {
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
