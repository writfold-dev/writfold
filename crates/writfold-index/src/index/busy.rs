//! A busy index is not a missing one. Another process's write locks the
//! index file for a moment, or for seconds on a large KB; a reader waits
//! for it and then says it is busy. Only an index that is not one, or not
//! this build's, is rebuilt ([`unusable`]).
use crate::error::KbError;
use rusqlite::{Connection, ErrorCode, OpenFlags};
use std::path::Path;
use std::time::Duration;

/// How long a command's read waits for another process's write.
pub const READ_WAIT: Duration = Duration::from_secs(10);

/// How long a write waits, and a read of a hook that gives context (the
/// session start, the prompt). A writer that waits for readers to leave
/// keeps new ones out meanwhile, and a hook must not hold up a call.
pub const BRIEF_WAIT: Duration = Duration::from_millis(500);

impl From<rusqlite::Error> for KbError {
    fn from(error: rusqlite::Error) -> Self {
        if is_busy(&error) {
            Self::Busy(READ_WAIT)
        } else {
            Self::Sqlite(error)
        }
    }
}

/// Whether another connection's lock is what failed.
pub fn is_busy(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
    )
}

/// Whether a write was refused because the file is no longer at the path
/// it was opened at: a rebuild has taken its place (`index::place`), and
/// the index to write is the one the pointer names now.
pub fn moved(error: &rusqlite::Error) -> bool {
    matches!(error, rusqlite::Error::SqliteFailure(failure, _)
        if failure.extended_code == rusqlite::ffi::SQLITE_READONLY_DBMOVED)
}

/// Whether the error says the file holds no index this build can read:
/// damaged, not a database, or without the tables. Any other error says
/// nothing about the file, so nothing is rebuilt for it.
pub fn unusable(error: &rusqlite::Error) -> bool {
    use rusqlite::Error;
    match error {
        Error::InvalidColumnType(..)
        | Error::FromSqlConversionFailure(..)
        | Error::Utf8Error(..) => true,
        Error::SqlInputError { msg, .. } => absent(msg),
        Error::SqliteFailure(failure, msg) => {
            matches!(
                failure.code,
                ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase
            ) || msg.as_deref().is_some_and(absent)
        }
        _ => false,
    }
}

/// Whether the error says the index file is damaged: SQLite found it
/// malformed, or a row does not read as the type its column has. Unlike
/// [`unusable`], a missing table is not damage once the index is open
/// (#1223): a query of ours that names no table is ours to fix.
pub fn damaged(error: &rusqlite::Error) -> bool {
    use rusqlite::Error;
    match error {
        Error::InvalidColumnType(..) | Error::FromSqlConversionFailure(..) => true,
        Error::SqliteFailure(failure, _) => matches!(
            failure.code,
            ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase
        ),
        _ => false,
    }
}

/// How every [`missing_row`] error begins: what [`disagrees`] tells it by.
const MISSING_ROW: &str = "a matched row is missing from ";

/// The error for a row that a match names and `table` does not hold
/// (`the full-text table`, `the table of names`): the tables of the index
/// disagree. Every read that finds this says it with this one error, so
/// that the recovery knows it (#1223).
pub fn missing_row(table: &str) -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
        Some(format!("{MISSING_ROW}{table}")),
    )
}

/// How an [`uneven`] error begins.
const UNEVEN: &str = "the index's tables hold different numbers of rows";

/// Every file with full text has one row of `names`, one of `fts` and one of
/// `tri`. A row lost from one of them leaves answers that look complete and
/// are not (#1263): `find` and `why` do not meet the row that is not there,
/// and a refresh may leave old text behind. So a reading command counts them
/// before it answers from the stored index, in one statement and so of one state of the file,
/// from the tables FTS5 keeps one row per entry in: counting `fts` itself
/// reads all its text. A row with other text is for `index check`.
pub fn uneven(conn: &Connection) -> rusqlite::Result<()> {
    let (names, words, grams): (i64, i64, i64) = conn.query_row(
        "SELECT (SELECT count(*) FROM names), (SELECT count(*) FROM fts_docsize), \
         (SELECT count(*) FROM tri_docsize)",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    if names == words && words == grams {
        return Ok(());
    }
    Err(rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
        Some(format!("{UNEVEN}: names={names} fts={words} tri={grams}")),
    ))
}

/// Whether the error says that tables of the index disagree with each
/// other: a row that a match names is missing ([`missing_row`], raised by
/// us), the tables are [`uneven`], or FTS5 found its own tables at odds (`SQLITE_CORRUPT_VTAB`).
/// Each table can be sound in itself then, so SQLite's check of the file
/// may pass over it.
pub fn disagrees(error: &rusqlite::Error) -> bool {
    matches!(error, rusqlite::Error::SqliteFailure(failure, said)
    if failure.extended_code == rusqlite::ffi::SQLITE_CORRUPT_VTAB
        || (failure.code == ErrorCode::DatabaseCorrupt
            && said.as_deref().is_some_and(|said| {
                said.starts_with(MISSING_ROW) || said.starts_with(UNEVEN)
            })))
}

fn absent(message: &str) -> bool {
    ["no such table", "no such column", "unsupported file format"]
        .iter()
        .any(|said| message.starts_with(said))
}

/// A hook's read of the index file, within [`BRIEF_WAIT`]. A hook that
/// does not get it says so ([`why`]): silence would read as nothing to
/// report.
///
/// The connection cannot change the index (`query_only`), and yet it is
/// not opened read-only (#1282). SQLite decides in three looks whether a
/// journal beside the file is a dead writer's: the journal is there,
/// nobody holds the write lock, the journal can be opened. A live writer
/// that undoes its transaction between the first look and the last is
/// taken for a dead one. A connection that may write the file settles
/// that under a lock and goes on, as every command's does. A read-only
/// one fails, at whichever of its reads meets it, and a refresh that
/// finds the KB changed undoes its transaction, so a hook met this while
/// agents edited. A hook therefore reads as a command does. What a dead
/// writer left half written it undoes, as a command's read would: that
/// is no change to the index, it is what makes the file readable.
pub fn peek(file: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    conn.busy_timeout(BRIEF_WAIT)?;
    conn.pragma_update(None, "query_only", true)?;
    conn.query_row("SELECT count(*) FROM meta", [], |r| r.get::<_, i64>(0))?;
    Ok(conn)
}

/// Why something was not read from the index, in the words a hook injects.
pub fn why(error: &KbError) -> String {
    match error {
        KbError::Busy(_) => "the index is busy (another process is writing it)".into(),
        KbError::Building { holder, .. } => format!("the index is being built by {holder}"),
        KbError::NoIndex {
            again: false,
            takes: None,
        } => "there is no index yet, and a hook builds none".into(),
        KbError::NoIndex {
            again: false,
            takes: Some(bytes),
        } => format!(
            "there is no index yet, and a hook builds none (`writfold kb brief` {})",
            crate::index::sibling::said(*bytes)
        ),
        KbError::NoIndex { again: true, .. } => {
            "the index has to be built again, and a hook builds none".into()
        }
        _ => "the index could not be read".into(),
    }
}

/// Whether the index was not there to read: busy, being built, or not
/// built yet. The next verb of a hook would meet the same, so it is not
/// asked.
pub fn unread(error: &KbError) -> bool {
    matches!(
        error,
        KbError::Busy(_) | KbError::Building { .. } | KbError::NoIndex { .. }
    )
}

pub use crate::time::span;

#[cfg(test)]
mod tests {
    use super::{KbError, is_busy, peek, unusable, why};
    use rusqlite::Connection;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    /// A refresh that finds the KB changed undoes its transaction. A hook
    /// that reads meanwhile must not take the journal that goes away for
    /// a dead writer's: none of its reads fails, the first on a new
    /// connection or a later one on the same.
    #[test]
    fn a_hook_reads_while_a_writer_undoes_its_transaction() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = std::env::temp_dir().join(format!("writfold-busy-undo-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("index.sqlite");
        let writer = Connection::open(&file)?;
        writer.execute_batch("CREATE TABLE meta(key, value); INSERT INTO meta VALUES ('a', 1)")?;
        let held = peek(&file)?;
        let again = || held.query_row("SELECT count(*) FROM meta", [], |r| r.get::<_, i64>(0));
        let stop = &AtomicBool::new(false);
        let failed = std::thread::scope(|scope| {
            let undoing = scope.spawn(move || -> rusqlite::Result<()> {
                while !stop.load(Ordering::Relaxed) {
                    writer.execute_batch(
                        "BEGIN IMMEDIATE; UPDATE meta SET value = value + 1; ROLLBACK",
                    )?;
                }
                Ok(())
            });
            let failed: Vec<String> = (0..ROUNDS)
                .flat_map(|_| [peek(&file).err(), again().err()])
                .flatten()
                .map(|error| format!("{error:?}"))
                .collect();
            stop.store(true, Ordering::Relaxed);
            undoing.join().map(|done| done.map(|()| failed))
        });
        let failed = failed.unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
        assert_eq!(failed, Vec::<String>::new());
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    /// Reads enough for the journal to go away during some of them.
    const ROUNDS: usize = 4000;

    /// What a dead writer left is undone by a hook's read as by a
    /// command's, and the hook reads. The hook's connection changes
    /// nothing in the index.
    #[test]
    fn a_dead_writers_journal_is_undone_and_the_hook_cannot_write()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("writfold-busy-dead-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("index.sqlite");
        Connection::open(&file)?.execute_batch("CREATE TABLE meta(key, value)")?;
        let journal = dir.join("index.sqlite-journal");
        std::fs::write(&journal, [0xd9_u8; 64])?;
        let conn = peek(&file)?;
        assert!(!journal.exists(), "the journal was left");
        let write = conn.execute_batch("INSERT INTO meta VALUES ('a', 1)").err();
        let refused = write.ok_or("a hook wrote the index")?.to_string();
        assert!(refused.contains("readonly"), "{refused}");
        let rows: i64 = conn.query_row("SELECT count(*) FROM meta", [], |r| r.get(0))?;
        assert_eq!(rows, 0);
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn a_locked_index_is_busy_and_a_hook_does_not_wait_for_it()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("writfold-busy-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("index.sqlite");
        let holder = Connection::open(&file)?;
        holder.execute_batch("CREATE TABLE IF NOT EXISTS meta(key, value)")?;
        assert!(peek(&file).is_ok());
        holder.execute_batch("BEGIN EXCLUSIVE")?;
        let started = Instant::now();
        assert!(peek(&file).err().is_some_and(|e| is_busy(&e)));
        assert!(started.elapsed() < Duration::from_secs(3));
        let other = Connection::open(&file)?;
        other.busy_timeout(Duration::ZERO)?;
        let locked = other
            .query_row("SELECT count(*) FROM meta", [], |r| r.get::<_, i64>(0))
            .err();
        assert!(locked.as_ref().is_some_and(|e| is_busy(e) && !unusable(e)));
        holder.execute_batch("ROLLBACK")?;
        let missing = other.query_row("SELECT 1 FROM absent", [], |r| r.get::<_, i64>(0));
        let missing = missing.err().ok_or("read an absent table")?;
        assert!(unusable(&missing) && !is_busy(&missing));
        assert_eq!(why(&missing.into()), "the index could not be read");
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    /// A lock met while FTS5 connects reads "vtable constructor failed",
    /// the words a damaged table can also give: the code is what says busy.
    #[test]
    fn a_lock_met_inside_fts5_is_busy_by_its_code() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("writfold-busy-fts-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("index.sqlite");
        let holder = Connection::open(&file)?;
        holder.execute_batch(
            "CREATE TABLE IF NOT EXISTS meta(key, value);
             CREATE VIRTUAL TABLE IF NOT EXISTS fts USING fts5(body)",
        )?;
        let reader = Connection::open(&file)?;
        reader.busy_timeout(Duration::ZERO)?;
        // The schema is read, the virtual table is not yet connected.
        reader.query_row("SELECT count(*) FROM meta", [], |r| r.get::<_, i64>(0))?;
        holder.execute_batch("BEGIN EXCLUSIVE")?;
        let met = reader
            .query_row("SELECT count(*) FROM fts", [], |r| r.get::<_, i64>(0))
            .err()
            .ok_or("read through an exclusive lock")?;
        assert!(
            met.to_string().contains("vtable constructor failed"),
            "{met}"
        );
        assert!(is_busy(&met) && !unusable(&met), "{met:?}");
        assert!(matches!(KbError::from(met), KbError::Busy(_)));
        holder.execute_batch("ROLLBACK")?;
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
