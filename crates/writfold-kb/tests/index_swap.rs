//! A rebuild is renamed over the live index only under the old file's
//! write lock (#1221). SQLite keeps a write's rollback journal at
//! `<index>-journal`; renamed into place while another process is in the
//! middle of a write, the new file would have that journal beside it, and
//! the next process to open it would roll the old file's pages back into
//! the new one. So: a rebuild waits for the writer within a bound and is
//! refused past it, with the live index untouched; a free index is
//! replaced; and a process that still has the replaced file open cannot
//! begin a write there, because SQLite refuses to open a journal for a
//! file that is no longer at its path. The last is SQLite's behaviour,
//! held here so that a later SQLite cannot drop it unnoticed.
mod support;

use rusqlite::Connection;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;
use support::{TestResult, World, world};
use writfold_kb::error::KbError;
use writfold_kb::{Verb, index};

/// The live index file of the world's KB.
fn index_file(w: &World) -> TestResult<PathBuf> {
    let dir = w.kb.join(".git/writfold");
    let found = std::fs::read_dir(&dir)?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            name.starts_with("kb-index-") && name.ends_with(".sqlite")
        });
    found.ok_or_else(|| format!("no index in {}", dir.display()).into())
}

fn built() -> TestResult<(World, PathBuf)> {
    let w = world(&[])?;
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{text}");
    let file = index_file(&w)?;
    Ok((w, file))
}

fn inode(file: &Path) -> TestResult<u64> {
    Ok(std::fs::metadata(file)?.ino())
}

/// Where SQLite keeps the rollback journal of a write to `file`.
fn journal(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push("-journal");
    PathBuf::from(name)
}

/// The first line of SQLite's own check of the whole file.
fn integrity(file: &Path) -> TestResult<String> {
    let conn = Connection::open(file)?;
    Ok(conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?)
}

/// A rebuild standing beside the index, as `attempt` leaves it before the
/// swap: the live index's content and more pages than it (a KB that grew).
fn rebuilt(file: &Path) -> TestResult<PathBuf> {
    let temporary = index::temporary(file, "rebuild");
    std::fs::copy(file, &temporary)?;
    Connection::open(&temporary)?.execute_batch(
        "CREATE TABLE grown(x);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
         INSERT INTO grown SELECT hex(randomblob(200)) FROM n;",
    )?;
    Ok(temporary)
}

/// A second connection in the middle of a write to the live index: with a
/// cache of one page, its journal is on disk and some of its pages are in
/// the file already.
fn mid_write(file: &Path) -> TestResult<Connection> {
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

fn verify(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::IndexVerify))
}

#[test]
fn a_rebuild_is_not_put_in_place_while_another_process_writes() -> TestResult {
    let (w, file) = built()?;
    let temporary = rebuilt(&file)?;
    let before = inode(&file)?;
    let writer = mid_write(&file)?;
    let refused = index::replace_within(&file, &temporary, Duration::from_millis(50));
    assert!(
        matches!(&refused, Err(KbError::Refused(why)) if why.contains("another process is writing the index")),
        "{refused:?}"
    );
    assert_eq!(inode(&file)?, before, "the live index is the same file");
    assert!(!temporary.exists(), "the unused rebuild is removed");
    assert!(
        journal(&file).exists(),
        "the writer's journal is beside its own file"
    );
    writer.execute_batch("ROLLBACK")?;
    drop(writer);
    assert_eq!(integrity(&file)?, "ok");
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

#[test]
fn a_free_index_is_replaced_and_the_old_file_takes_no_more_writes() -> TestResult {
    let (w, file) = built()?;
    let before = inode(&file)?;
    // A process that opened the index before the swap and still has it.
    let old = Connection::open(&file)?;
    let rows: i64 = old.query_row("SELECT count(*) FROM files", [], |r| r.get(0))?;
    let temporary = rebuilt(&file)?;
    index::replace_within(&file, &temporary, Duration::from_millis(50))?;
    assert_ne!(inode(&file)?, before, "the rebuild is in place");
    // It goes on reading the file it opened, whole.
    let again: i64 = old.query_row("SELECT count(*) FROM files", [], |r| r.get(0))?;
    assert_eq!(again, rows);
    // It cannot begin a write there: no journal appears beside the new file.
    let refused = old
        .execute_batch("BEGIN IMMEDIATE; UPDATE files SET size = size + 1;")
        .err();
    let code = match &refused {
        Some(rusqlite::Error::SqliteFailure(e, _)) => e.extended_code,
        _ => 0,
    };
    assert_eq!(
        code,
        rusqlite::ffi::SQLITE_READONLY_DBMOVED,
        "SQLite refuses a journal for a file that left its path: {refused:?}"
    );
    assert!(!journal(&file).exists(), "no journal beside the new file");
    drop(old);
    assert_eq!(integrity(&file)?, "ok");
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

#[test]
fn a_dead_writers_journal_is_rolled_back_into_its_own_file_before_the_swap() -> TestResult {
    let (_w, file) = built()?;
    let temporary = rebuilt(&file)?;
    // A writer killed in the middle of its write: its journal stays, and
    // nothing holds the file. (The copy is taken with the writer alive, as
    // a kill leaves both files.)
    let writer = mid_write(&file)?;
    let (dead, dead_journal) = (
        file.with_extension("dead"),
        file.with_extension("dead-journal"),
    );
    std::fs::copy(&file, &dead)?;
    std::fs::copy(journal(&file), &dead_journal)?;
    writer.execute_batch("ROLLBACK")?;
    drop(writer);
    std::fs::rename(&dead, &file)?;
    std::fs::rename(&dead_journal, journal(&file))?;
    index::replace_within(&file, &temporary, Duration::from_millis(50))?;
    assert!(!journal(&file).exists(), "the journal went with its file");
    assert_eq!(integrity(&file)?, "ok");
    let pages: i64 =
        Connection::open(&file)?.query_row("SELECT count(*) FROM grown", [], |r| r.get(0))?;
    assert_eq!(pages, 2000, "the rebuild is whole");
    Ok(())
}
