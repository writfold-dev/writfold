//! A busy index is not a missing one. Another process's write locks the
//! index file for a moment, or for seconds on a large KB; a reader waits
//! for it and then says it is busy. Only an index that is not one, or not
//! this build's, is rebuilt ([`unusable`]).
use rusqlite::{Connection, ErrorCode, OpenFlags};
use std::path::Path;
use std::time::Duration;

/// How long a command's read waits for another process's write.
pub const READ_WAIT: Duration = Duration::from_secs(10);

/// How long a write waits, and a hook. A writer that waits for readers to
/// leave keeps new ones out meanwhile, and a hook must not hold up a call.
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

fn absent(message: &str) -> bool {
    ["no such table", "no such column", "unsupported file format"]
        .iter()
        .any(|said| message.starts_with(said))
}

/// A hook's read of the index file: `None` when there is none it can read
/// within [`BRIEF_WAIT`], and the hook then says less.
pub fn peek(file: &Path) -> Option<Connection> {
    let conn = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    conn.busy_timeout(BRIEF_WAIT).ok()?;
    conn.query_row("SELECT count(*) FROM meta", [], |r| r.get::<_, i64>(0))
        .ok()?;
    Some(conn)
}

#[cfg(test)]
mod tests {
    use super::{is_busy, peek, unusable};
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
        assert!(peek(&file).is_some());
        holder.execute_batch("BEGIN EXCLUSIVE")?;
        let started = Instant::now();
        assert!(peek(&file).is_none());
        assert!(started.elapsed() < Duration::from_secs(3));
        let other = Connection::open(&file)?;
        other.busy_timeout(Duration::ZERO)?;
        let locked = other
            .query_row("SELECT count(*) FROM meta", [], |r| r.get::<_, i64>(0))
            .err();
        assert!(locked.as_ref().is_some_and(|e| is_busy(e) && !unusable(e)));
        holder.execute_batch("ROLLBACK")?;
        let missing = other.query_row("SELECT 1 FROM absent", [], |r| r.get::<_, i64>(0));
        assert!(missing.err().is_some_and(|e| unusable(&e) && !is_busy(&e)));
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
