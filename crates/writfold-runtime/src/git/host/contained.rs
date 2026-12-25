//! Whether a contained command that could write has started, in this
//! process or in an earlier one of the session. In `open` your filters run
//! as configured only until then.
use crate::contain::Spec;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

static WROTE: AtomicBool = AtomicBool::new(false);
/// Where a session's record says it, for a resume.
static MARK: Mutex<Option<PathBuf>> = Mutex::new(None);

fn mark() -> std::sync::MutexGuard<'static, Option<PathBuf>> {
    MARK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn keep(at: &Path) {
    // Not written, a resume does not know it; this process still does.
    if let Some(folder) = at.parent() {
        std::fs::create_dir_all(folder).unwrap_or_default();
    }
    std::fs::write(at, "").unwrap_or_default();
}

/// The session whose record is `record` begins or resumes.
pub(super) fn session(record: Option<&Path>) {
    let at = record.map(|record| record.with_extension("sandboxed"));
    if let Some(at) = &at {
        if at.exists() {
            WROTE.store(true, Ordering::SeqCst);
        } else if sandbox_has_written() {
            keep(at);
        }
    }
    *mark() = at;
}

/// The command of `spec` is about to start.
pub(super) fn starting(spec: &Spec<'_>) {
    if can_write(spec.write, &spec.more.write, spec.outputs) {
        WROTE.store(true, Ordering::SeqCst);
        if let Some(at) = mark().as_deref() {
            keep(at);
        }
    }
}

/// The work tree, a folder beyond it, or a gate's declared outputs.
fn can_write(tree: bool, folders: &[PathBuf], outputs: &[PathBuf]) -> bool {
    tree || !folders.is_empty() || !outputs.is_empty()
}

/// Whether such a command has started. It is never unset.
pub fn sandbox_has_written() -> bool {
    WROTE.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::{can_write, sandbox_has_written, session};
    use crate::testdir::Dir;

    #[test]
    fn a_resumed_session_knows_that_the_sandbox_wrote() -> std::io::Result<()> {
        let dir = Dir::new("sandbox-mark")?;
        let record = dir.join("session.record");
        std::fs::write(record.with_extension("sandboxed"), "")?;
        session(Some(&record));
        assert!(sandbox_has_written());
        session(None);
        Ok(())
    }

    #[test]
    fn each_way_a_contained_command_writes_counts_and_a_reader_does_not() {
        let some = ["x".into()];
        // A child that was not given a right, and a command a project
        // never lets out: both run contained with the tree writable.
        assert!(can_write(true, &[], &[]));
        // A gate with declared outputs writes nothing else.
        assert!(can_write(false, &[], &some));
        assert!(can_write(false, &some, &[]));
        assert!(!can_write(false, &[], &[]));
    }
}
