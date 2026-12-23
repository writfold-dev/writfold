//! A scratch directory for tests that removes itself when dropped, also
//! when the test panics. Tests that made their directories by hand left
//! them in the temp directory, and a few thousand runs of them filled
//! `/tmp`'s inodes. Use this instead of `temp_dir().join(..)`.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub use crate::own_home::{OWN, command};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A new, empty directory under the temp directory, named for `tag`, the
/// process and a counter, so no two tests share one.
#[derive(Debug)]
pub struct Dir(PathBuf);

impl Dir {
    /// Create it. A directory that cannot be made is an error for the test
    /// to report.
    pub fn new(tag: &str) -> std::io::Result<Dir> {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let at = std::env::temp_dir().join(format!("writfold-{tag}-{}-{n}", std::process::id()));
        // A directory left by an earlier process is cleared; none is fine.
        std::fs::remove_dir_all(&at).ok();
        std::fs::create_dir_all(&at)?;
        Ok(Dir(at))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl std::ops::Deref for Dir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Dir {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        // Best effort: a directory that is already gone is the goal.
        std::fs::remove_dir_all(&self.0).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dir_is_unique_and_gone_when_dropped_even_after_a_panic() -> std::io::Result<()> {
        let (one, two) = (Dir::new("t")?, Dir::new("t")?);
        assert_ne!(one.path(), two.path());
        let at = one.path().to_path_buf();
        std::fs::write(at.join("f"), "x")?;
        drop(one);
        assert!(!at.exists());
        let kept = two.path().to_path_buf();
        let caught = std::panic::catch_unwind(move || {
            let _held = two;
            std::panic::resume_unwind(Box::new("boom"));
        });
        assert!(caught.is_err());
        assert!(!kept.exists());
        Ok(())
    }
}
