//! A temporary directory that removes itself on every path out: a normal
//! return, an early `?`, and an unwinding panic. Production code that
//! needs scratch space under the temporary directory holds one of these
//! from the moment the name is chosen, so no error path can leave it.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A path under a base directory that is removed (as a directory tree)
/// when this value is dropped.
#[derive(Debug)]
pub(crate) struct Tmp(PathBuf);

impl Tmp {
    /// Choose a unique name under `base` for `tag` without creating it.
    /// The name carries the process, the clock and a counter, so two calls
    /// in one process never share one.
    pub(crate) fn reserve_in(base: &Path, tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        Self(base.join(format!("writfold-{tag}-{}-{nanos}-{n}", std::process::id())))
    }

    /// Choose a unique name and create the private directory.
    pub(crate) fn create_in(base: &Path, tag: &str) -> std::io::Result<Self> {
        use std::os::unix::fs::DirBuilderExt;
        let tmp = Self::reserve_in(base, tag);
        std::fs::DirBuilder::new().mode(0o700).create(&tmp.0)?;
        Ok(tmp)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a leftover temporary directory does not change what the caller reports"
        )]
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use writfold_runtime::testdir::Dir;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn empty(base: &Dir) -> std::io::Result<bool> {
        Ok(std::fs::read_dir(base.path())?.next().is_none())
    }

    #[test]
    fn names_are_unique_within_one_process() -> TestResult {
        let base = Dir::new("tmpdir-unique")?;
        let (one, two) = (
            Tmp::create_in(base.path(), "t")?,
            Tmp::create_in(base.path(), "t")?,
        );
        assert_ne!(one.path(), two.path());
        Ok(())
    }

    #[test]
    fn the_directory_goes_on_drop_early_return_and_panic() -> TestResult {
        let base = Dir::new("tmpdir-drop")?;
        {
            let tmp = Tmp::create_in(base.path(), "t")?;
            std::fs::write(tmp.path().join("f"), "x")?;
        }
        assert!(empty(&base)?);
        let early = |b: &Path| -> std::io::Result<()> {
            let tmp = Tmp::create_in(b, "t")?;
            std::fs::write(tmp.path().join("no/such/dir"), "x")?;
            Ok(())
        };
        assert!(early(base.path()).is_err());
        assert!(empty(&base)?);
        let at = base.path().to_path_buf();
        let caught = std::panic::catch_unwind(move || {
            let _tmp = Tmp::create_in(&at, "t");
            std::panic::resume_unwind(Box::new("boom"));
        });
        assert!(caught.is_err());
        assert!(empty(&base)?);
        Ok(())
    }

    #[test]
    fn a_reserved_name_is_not_created() -> TestResult {
        let base = Dir::new("tmpdir-reserve")?;
        let tmp = Tmp::reserve_in(base.path(), "t");
        assert!(!tmp.path().exists());
        Ok(())
    }
}
