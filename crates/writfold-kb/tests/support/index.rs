//! What the tests of the index's files share (#1226): the directory, the
//! pointer, a finished build beside the index, a writer in the middle of
//! a write.
use super::{TestResult, World, world};
use rusqlite::Connection;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use writfold_kb::Verb;
use writfold_kb::index::place::Place;

pub fn dir(w: &World) -> PathBuf {
    w.kb.join(".git/writfold")
}

pub fn names(w: &World, keep: impl Fn(&str) -> bool) -> TestResult<Vec<String>> {
    let mut found: Vec<String> = std::fs::read_dir(dir(w))?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| keep(n))
        .collect();
    found.sort();
    Ok(found)
}

/// Every index file in the directory, named by a pointer or not.
pub fn index_files(w: &World) -> TestResult<Vec<String>> {
    names(w, |n| n.starts_with("kb-index-") && n.ends_with(".sqlite"))
}

pub fn leftovers(w: &World) -> TestResult<Vec<String>> {
    names(w, |n| n.ends_with(".tmp") || n.ends_with("-journal"))
}

pub fn pointer(w: &World) -> TestResult<PathBuf> {
    let found = names(w, |n| n.ends_with(".current"))?;
    match found.as_slice() {
        [one] => Ok(dir(w).join(one)),
        other => Err(format!("pointers: {other:?}").into()),
    }
}

/// The index file the pointer names.
pub fn current(w: &World) -> TestResult<PathBuf> {
    w.index()
}

pub fn status(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::IndexStatus))
}

pub fn verify(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::IndexVerify))
}

pub fn built() -> TestResult<(World, PathBuf, Place)> {
    let w = world(&[])?;
    let (text, exit) = status(&w)?;
    assert_eq!(exit, 0, "{text}");
    let file = current(&w)?;
    let place = Place::beside(&file).ok_or("an index file name")?;
    assert_eq!(place.current().as_deref(), Some(file.as_path()));
    Ok((w, file, place))
}

/// Where SQLite keeps the rollback journal of a write to `file`.
pub fn journal(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push("-journal");
    PathBuf::from(name)
}

/// The first line of SQLite's own check of the whole file.
pub fn integrity(conn: &Connection) -> TestResult<String> {
    Ok(conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?)
}

pub fn files(conn: &Connection) -> TestResult<(i64, i64)> {
    Ok(
        conn.query_row("SELECT count(*), sum(size) FROM files", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?,
    )
}

/// A finished build beside the index, as a rebuild leaves it before it is
/// put in place: the content of `file` and more pages than it.
pub fn rebuilt(place: &Place, file: &Path) -> TestResult<PathBuf> {
    let temporary = place.temporary("rebuild");
    std::fs::copy(file, &temporary)?;
    Connection::open(&temporary)?.execute_batch(
        "CREATE TABLE grown(x);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
         INSERT INTO grown SELECT hex(randomblob(200)) FROM n;",
    )?;
    Ok(temporary)
}

/// A second connection in the middle of a write to `file`: with a cache
/// of one page, its journal is on disk and some of its pages are in the
/// file already.
pub fn mid_write(file: &Path) -> TestResult<Connection> {
    let conn = Connection::open(file)?;
    conn.execute_batch(
        "PRAGMA cache_size = 1;
         BEGIN IMMEDIATE;
         UPDATE files SET size = size + 1;
         UPDATE refs SET line = line + 1;",
    )?;
    assert!(journal(file).exists(), "the writer has a journal");
    Ok(conn)
}

/// More KB for the next rebuild, so that its file differs from the last.
pub fn grow(w: &World) -> TestResult {
    for n in 0..40 {
        std::fs::write(
            w.kb.join(format!("harbor/grown-{n}.md")),
            format!(
                "# Grown {n}\n\n{}\n",
                "More text for the index. ".repeat(200)
            ),
        )?;
    }
    Ok(())
}

/// Overwrite the root page of `table`'s tree: the `meta` rows still read,
/// and the first query of the table finds the file malformed.
pub fn damage(file: &Path, table: &str) -> TestResult {
    let (page, size): (u64, u64) = {
        let conn = Connection::open(file)?;
        let page = conn.query_row(
            "SELECT rootpage FROM sqlite_schema WHERE name = ?1",
            [table],
            |r| r.get(0),
        )?;
        (page, conn.query_row("PRAGMA page_size", [], |r| r.get(0))?)
    };
    let mut raw = std::fs::OpenOptions::new().write(true).open(file)?;
    raw.seek(SeekFrom::Start((page - 1) * size))?;
    raw.write_all(&vec![0xA5; usize::try_from(size)?])?;
    Ok(())
}

/// Leave `records_path` disagreeing with `records`, in a file that is well
/// formed and whose table is right: the index holds one path the table
/// does not. `quick_check` passes it.
pub fn disagreeing(file: &Path) -> TestResult {
    const LAST: &str = "(SELECT id FROM records ORDER BY path DESC LIMIT 1)";
    let held = Connection::open(file)?;
    let changed = held.execute(
        &format!("UPDATE records SET path = path || 'x' WHERE id = {LAST}"),
        [],
    )?;
    assert!(changed > 0);
    let (sql, root): (String, i64) = held.query_row(
        "SELECT sql, rootpage FROM sqlite_master WHERE name = 'records_path'",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    // Change the table back while SQLite does not know of the index.
    held.execute_batch(
        "PRAGMA writable_schema = ON; DELETE FROM sqlite_master WHERE name = 'records_path'",
    )?;
    drop(held);
    let held = Connection::open(file)?;
    held.execute(
        &format!("UPDATE records SET path = substr(path, 1, length(path) - 1) WHERE id = {LAST}"),
        [],
    )?;
    held.execute_batch("PRAGMA writable_schema = ON")?;
    held.execute(
        "INSERT INTO sqlite_master VALUES ('index', 'records_path', 'records', ?1, ?2)",
        (root, sql),
    )?;
    drop(held);
    let held = Connection::open(file)?;
    let check = |pragma: &str| held.query_row::<String, _, _>(pragma, [], |r| r.get(0));
    assert_eq!(check("PRAGMA quick_check(1)")?, "ok");
    assert_ne!(check("PRAGMA integrity_check(1)")?, "ok");
    Ok(())
}
