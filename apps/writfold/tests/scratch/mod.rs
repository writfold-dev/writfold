//! A scratch directory that removes itself when dropped, also when the
//! test panics. This crate may not depend on `writfold-runtime`, so this
//! is the small local twin of its `testdir::Dir`: tests that made their
//! directories by hand left them in `/tmp` and ran it out of inodes.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A new, empty directory under the temp directory, unique to the
/// process and the call.
pub struct Dir(PathBuf);

impl Dir {
    pub fn new(tag: &str) -> std::io::Result<Dir> {
        Dir::under(&std::env::temp_dir(), tag)
    }

    /// The same, under `root`: for a test whose folder must share a file
    /// system with something it links.
    pub fn under(root: &Path, tag: &str) -> std::io::Result<Dir> {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let at = root.join(format!("writfold-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at)?;
        Ok(Dir(at))
    }
}

impl std::ops::Deref for Dir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
