//! The descriptors this process reads other index files through (#1357).
//!
//! SQLite's locks are POSIX locks, a process's and a file's: closing any
//! descriptor of a file drops every one the process has on it, another
//! thread's too, and SQLite does not learn of it. It holds back its own
//! closes, but not the close of a descriptor it did not open. So the
//! descriptor a file is copied through stays open while the file has a
//! name, and one copier at a time has it, since copiers share its position.
use std::fs::File;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, TryLockError};

/// One file's descriptor, locked by whoever reads through it.
pub(super) type Source = Arc<Mutex<File>>;

/// Each under its file's device and inode.
static HELD: Mutex<Vec<((u64, u64), Source)>> = Mutex::new(Vec::new());

/// Whether `source` may still be reached: one being read, or one that
/// cannot be asked, is kept.
fn named(source: &Source) -> bool {
    match source.try_lock() {
        Ok(file) => file.metadata().map_or(true, |m| m.nlink() > 0),
        Err(TryLockError::Poisoned(_) | TryLockError::WouldBlock) => true,
    }
}

/// The descriptor of the file at `path`, opened at the first call.
pub(super) fn source(path: &Path) -> std::io::Result<Source> {
    let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    // A file with no name is opened by nobody, and its room is wanted back:
    // first, so that a path that is gone frees it too.
    held.retain(|(_, source)| named(source));
    let at = std::fs::symlink_metadata(path)?;
    // A link's file has other users, and is not opened.
    if at.is_symlink() {
        return Err(std::io::Error::other("a link is no index"));
    }
    let node = (at.dev(), at.ino());
    if let Some((_, source)) = held.iter().find(|(of, _)| *of == node) {
        return Ok(Arc::clone(source));
    }
    let file = crate::files::open(path)?;
    let opened = file.metadata()?;
    let source = Arc::new(Mutex::new(file));
    held.push(((opened.dev(), opened.ino()), Arc::clone(&source)));
    Ok(source)
}
