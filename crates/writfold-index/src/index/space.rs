//! Where a check, a verify and a rebuild need room (#1248): one directory,
//! the index's, for their copies, their rebuilds and SQLite's sorter files,
//! and that directory's name in the error when it is full.
use crate::error::{KbError, Result};
use rusqlite::{Connection, ErrorCode};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The variable by which a user puts SQLite's temporary files elsewhere.
const CHOSEN: &str = "SQLITE_TMPDIR";

/// The directory SQLite was given, if it was.
static SORTER: OnceLock<PathBuf> = OnceLock::new();

/// Have SQLite make its temporary files in `dir`, unless `SQLITE_TMPDIR`
/// says where. The setting is one for the whole process and is made once:
/// changing it while another thread sorts is not safe.
pub(super) fn sort_beside(dir: &Path) {
    if std::env::var_os(CHOSEN).is_some() {
        return;
    }
    let Some(path) = dir.to_str() else {
        return;
    };
    SORTER.get_or_init(|| {
        let set = Connection::open_in_memory()
            .and_then(|conn| conn.pragma_update(None, "temp_store_directory", path));
        match set {
            Ok(()) => dir.to_path_buf(),
            // SQLite refuses a directory it cannot write: it keeps its own
            // choice, and whatever writes there says why it could not.
            Err(_) => PathBuf::new(),
        }
    });
}

/// `result`, or for a full disk the error that names where room is needed.
pub(super) fn named<T>(result: Result<T>, dir: &Path) -> Result<T> {
    result.map_err(|error| {
        let full = match &error {
            KbError::Sqlite(e) => e.sqlite_error_code() == Some(ErrorCode::DiskFull),
            KbError::Io(e) => e.kind() == std::io::ErrorKind::StorageFull,
            _ => false,
        };
        if !full {
            return error;
        }
        let elsewhere = std::env::var_os(CHOSEN).map(PathBuf::from);
        KbError::Full(places(dir, elsewhere.as_deref()))
    })
}

fn places(dir: &Path, sorter: Option<&Path>) -> String {
    let dir = dir.display();
    match sorter {
        Some(sorter) => format!(
            "{dir} (the index's copy and rebuild) or {} ({CHOSEN}, SQLite's sorter files)",
            sorter.display()
        ),
        None => format!("{dir} (the index's copy, its rebuild and SQLite's sorter files)"),
    }
}

#[cfg(test)]
mod tests {
    use super::{named, places};
    use crate::error::{KbError, Result};
    use std::path::Path;

    #[test]
    fn a_full_disk_names_its_directory_and_nothing_else_is_renamed() {
        let dir = Path::new("/kb/.git/writfold");
        let full = || -> Result<()> {
            Err(KbError::Sqlite(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_FULL),
                None,
            )))
        };
        let said = named(full(), dir).map_or_else(|e| e.to_string(), |()| String::new());
        assert!(
            said.contains("disk is full in /kb/.git/writfold ("),
            "{said}"
        );
        let other: Result<()> = Err(KbError::Refused("no".into()));
        assert!(matches!(named(other, dir), Err(KbError::Refused(_))));
        let both = places(dir, Some(Path::new("/elsewhere")));
        assert!(both.contains("/kb/.git/writfold") && both.contains("/elsewhere (SQLITE_TMPDIR"));
    }
}
