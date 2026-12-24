//! Putting a finished rebuild in the live index's place, under the old
//! file's write lock (#1221), with the cached verdicts carried over.
use super::busy;
use crate::error::{KbError, Result};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::time::Duration;

/// How long a finished rebuild waits for a writer of the live index before
/// it gives up its place. The wait holds no lock, so nobody waits behind it.
pub const SWAP_WAIT: Duration = Duration::from_secs(30);

/// Move a freshly built index at `temporary` over `file`, carrying over
/// cached verdicts of citations whose token text is unchanged.
pub fn replace(file: &Path, temporary: &Path) -> Result<()> {
    replace_within(file, temporary, SWAP_WAIT)
}

/// The write lock of the index at `file`, held on a connection of its own,
/// or `None` when no index is there. Taking it reads the file, which
/// rolls a dead writer's journal back into the file it belongs to; while
/// it is held no other process has a rollback journal at this path.
fn hold(file: &Path, wait: Duration) -> Result<Option<Connection>> {
    if !file.exists() {
        return Ok(None);
    }
    // A file that does not open as a database has no writer to wait for.
    let Ok(conn) = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE) else {
        return Ok(None);
    };
    conn.busy_timeout(wait)?;
    match conn.execute_batch("BEGIN IMMEDIATE") {
        Ok(()) => Ok(Some(conn)),
        Err(error) if busy::is_busy(&error) => {
            Err(KbError::Refused(
                "another process is writing the index, so the rebuild was not put in its place; run the command again".into(),
            ))
        }
        // Not a database, or malformed: nothing of it is worth waiting for.
        Err(_) => Ok(None),
    }
}

/// [`replace`], waiting at most `wait` for a writer of the live index.
///
/// The rename happens under the old file's write lock (#1221). SQLite
/// keeps a write's rollback journal at `<file>-journal`: renamed over
/// while another process is in the middle of a write, the new file would
/// have that journal beside it, and the next process to open it would
/// roll the old file's pages back into the new one. A process that still
/// has the old file open afterwards cannot begin a write there: SQLite
/// refuses to open a journal for a file that is no longer at its path
/// (`SQLITE_READONLY_DBMOVED`; `tests/index_swap.rs` holds it to that).
pub fn replace_within(file: &Path, temporary: &Path, wait: Duration) -> Result<()> {
    let held = match hold(file, wait) {
        Ok(held) => held,
        Err(error) => {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "best-effort cleanup of a rebuild that is not used"
            )]
            let _ = std::fs::remove_file(temporary);
            return Err(error);
        }
    };
    let done = replace_held(file, temporary);
    drop(held);
    done
}

/// [`replace`] for a caller that holds the old file's write lock already
/// (a verify's repair, which confirms the generation under it).
pub fn replace_held(file: &Path, temporary: &Path) -> Result<()> {
    if file.exists() {
        let conn = Connection::open(temporary)?;
        let keep = format!(
            "ATTACH DATABASE {} AS old;
             INSERT OR IGNORE INTO cite_checks SELECT c.* FROM old.cite_checks c
               JOIN old.citations o ON o.path = c.path AND o.ord = c.ord
               JOIN main.citations n ON n.path = c.path AND n.ord = c.ord
               WHERE o.raw = n.raw;
             DETACH DATABASE old;",
            quote(&file.to_string_lossy())
        );
        #[expect(
            clippy::let_underscore_must_use,
            reason = "cache carry-over; misses are recomputed"
        )]
        let _ = conn.execute_batch(&keep);
    }
    std::fs::File::open(temporary)?.sync_all()?;
    std::fs::rename(temporary, file)?;
    Ok(())
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}
