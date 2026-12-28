//! The file a rebuild or a verify builds the index into. It is removed,
//! with its journal, on every way out (#1249): a build that failed on a full
//! disk must not keep the disk full. After the rename into the index's
//! place nothing is at its name, and the drop does nothing.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Removes the temporary index file it names when it is dropped.
pub(super) struct Partial<'a>(pub(super) &'a Path);

impl Drop for Partial<'_> {
    fn drop(&mut self) {
        let mut journal = OsString::from(self.0);
        journal.push("-journal");
        for file in [self.0, PathBuf::from(journal).as_path()] {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "best-effort cleanup; there is often nothing there"
            )]
            let _ = std::fs::remove_file(file);
        }
    }
}
