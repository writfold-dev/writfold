//! The paths of the files that hold an ID, read without their text (#1252).
use crate::error::Result;
use rusqlite::{Connection, OptionalExtension};
use std::collections::BTreeSet;

/// The paths under `runs/` of the files that hold `phrase`, in order: what
/// `SELECT DISTINCT path FROM fts WHERE fts MATCH ?1 AND path LIKE 'runs/%'
/// ORDER BY path` gave.
///
/// That statement loaded the whole text of every file that holds the phrase
/// to test its path: FTS5 loads every column of a row it returns (#1231, #1252).
/// So the match is asked for rowids alone, which reads no row, and each
/// path comes from `names` by its row (#1235). A matched row that `names`
/// does not hold is damage, as it was when FTS5 read the row itself; nothing
/// is answered from the rows that are left.
pub(super) fn mentioning(conn: &Connection, phrase: &str) -> Result<Vec<String>> {
    let _held = crate::index::search::snapshot(conn)?;
    let matching = conn
        .prepare_cached("SELECT rowid FROM fts WHERE fts MATCH ?1")?
        .query_map([phrase], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<BTreeSet<_>>>()?;
    let mut name =
        conn.prepare_cached("SELECT path, path LIKE 'runs/%' FROM names WHERE row = ?1")?;
    let mut paths = Vec::new();
    for row in matching {
        let (path, under_runs) = name
            .query_row([row], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?))
            })
            .optional()?
            .ok_or_else(|| crate::index::busy::missing_row("the table of names"))?;
        if under_runs {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}
