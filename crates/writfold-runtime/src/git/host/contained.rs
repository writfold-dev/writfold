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

/// `record` with `.kind` after its whole name, so that a dot in a session's
/// ID shares nothing.
pub(super) fn beside(record: &Path, kind: &str) -> PathBuf {
    let mut name = record.as_os_str().to_owned();
    name.push(".");
    name.push(kind);
    name.into()
}

/// The session whose record is `record` begins or resumes.
pub(super) fn session(record: Option<&Path>) {
    let at = record.map(|record| beside(record, "sandboxed"));
    if let Some(at) = &at {
        if at.exists() {
            WROTE.store(true, Ordering::SeqCst);
        } else if sandbox_has_written() {
            keep(at);
        }
    }
    *mark() = at;
}

fn wrote() {
    WROTE.store(true, Ordering::SeqCst);
    if let Some(at) = mark().as_deref() {
        keep(at);
    }
}

/// The command of `spec` is about to start.
pub(super) fn starting(spec: &Spec<'_>) {
    if can_write(spec.write, &spec.more.write) {
        wrote();
    }
}

/// A child that was not given every right is about to begin: it is held in
/// the sandbox, whether or not it starts a command.
pub fn child_held_in() {
    wrote();
}

/// The work tree or a folder beyond it. A gate's declared outputs are not
/// counted: its sandbox is there for its receipt.
fn can_write(tree: bool, folders: &[PathBuf]) -> bool {
    tree || !folders.is_empty()
}

/// Whether such a command or child has started. It is never unset.
pub fn sandbox_has_written() -> bool {
    WROTE.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::{beside, can_write, sandbox_has_written, session};
    use crate::testdir::Dir;

    #[test]
    fn a_resumed_session_knows_that_the_sandbox_wrote() -> std::io::Result<()> {
        let dir = Dir::new("sandbox-mark")?;
        let record = dir.join("id.with.dots");
        std::fs::write(beside(&record, "sandboxed"), "")?;
        session(Some(&record));
        assert!(sandbox_has_written());
        session(None);
        assert_ne!(
            beside(&record, "next"),
            beside(&dir.join("id.with"), "next")
        );
        Ok(())
    }

    #[test]
    fn a_command_that_can_write_the_tree_or_a_folder_counts() {
        assert!(can_write(true, &[]));
        assert!(can_write(false, &["x".into()]));
        // A gate with declared outputs has neither.
        assert!(!can_write(false, &[]));
    }
}
