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

/// Whether the error says that tables of the index disagree with each
/// other: a row that a match names is missing ([`missing_row`], raised by
/// us), or FTS5 found its own tables at odds (`SQLITE_CORRUPT_VTAB`).
/// Each table can be sound in itself then, so SQLite's check of the file
/// may pass over it.
pub fn disagrees(error: &rusqlite::Error) -> bool {
    matches!(error, rusqlite::Error::SqliteFailure(failure, said)
        if failure.extended_code == rusqlite::ffi::SQLITE_CORRUPT_VTAB
            || (failure.code == ErrorCode::DatabaseCorrupt
                && said.as_deref().is_some_and(|said| said.starts_with(MISSING_ROW))))
}

fn absent(message: &str) -> bool {
    ["no such table", "no such column", "unsupported file format"]
        .iter()
        .any(|said| message.starts_with(said))
}

/// A hook's read of the index file, within [`BRIEF_WAIT`]. A hook that
/// does not get it says so ([`why`]): silence would read as nothing to
/// report.
pub fn peek(file: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(BRIEF_WAIT)?;
    conn.query_row("SELECT count(*) FROM meta", [], |r| r.get::<_, i64>(0))?;
    Ok(conn)
}

/// Why something was not read from the index, in the words a hook injects.
pub fn why(error: &KbError) -> String {
    match error {
        KbError::Busy(_) => "the index is busy (another process is writing it)".into(),
        KbError::Building { holder, .. } => format!("the index is being built by {holder}"),
        KbError::NoIndex { again: false } => "there is no index yet, and a hook builds none".into(),
        KbError::NoIndex { again: true } => {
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

/// A wait in words: `100 s`, or `500 ms` below a second.
pub fn span(wait: Duration) -> String {
    match wait.as_secs() {
        0 => format!("{} ms", wait.as_millis()),
        secs => format!("{secs} s"),
    }
}

#[cfg(test)]
mod tests {
    use super::{KbError, is_busy, peek, unusable, why};
    use rusqlite::Connection;
    use std::time::{Duration, Instant};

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
