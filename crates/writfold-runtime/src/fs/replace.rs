//! A file written whole (#1679): a reader, and a machine that lost power,
//! finds the old one or the new one. Every replacing write goes through
//! here; the quality gate refuses a rename elsewhere.
use rustix::fs::{FlockOperation, flock};
use std::fs::{File, OpenOptions, Permissions};
use std::io::{self, Write as _};
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// What the file is worth.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Keep {
    /// Synced, and the directory after the rename. Keeps the mode the file
    /// had; a new one is private.
    Durable,
    /// As `Durable`, and private whatever the file was: a credential.
    Secret,
    /// What can be made again: not synced. Keeps the mode as `Durable`.
    Cache,
}

/// A step just done, for the tests that stop a write there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Written,
    Synced,
    Renamed,
}

/// A name beside `path` that no other write of this machine uses.
fn temporary(path: &Path) -> io::Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    beside(path, &format!("{}-{n}.tmp", std::process::id()))
}

/// `.NAME.kind` in the folder of `path`; a long name is cut.
fn beside(path: &Path, kind: &str) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the path names no file"))?;
    let name: String = name.to_string_lossy().chars().take(48).collect();
    Ok(path.with_file_name(format!(".{name}.{kind}")))
}

/// The folder of `path`, the working one for a bare name.
fn folder(path: &Path) -> &Path {
    (path.parent().filter(|p| !p.as_os_str().is_empty())).unwrap_or(Path::new("."))
}

/// Puts `bytes` at `path`, whole or not at all. The folder must be there.
/// A link at `path` is replaced, not followed.
pub fn replace(path: &Path, bytes: &[u8], keep: Keep) -> io::Result<()> {
    replace_probed(path, bytes, keep, &|_| {})
}

/// [`replace`]; `probe` is told each step just done.
pub fn replace_probed(
    path: &Path,
    bytes: &[u8],
    keep: Keep,
    probe: &dyn Fn(Step),
) -> io::Result<()> {
    let temp = temporary(path)?;
    let moved = staged(path, &temp, bytes, keep, probe);
    if moved.is_err() {
        // A leftover does not change what is reported.
        std::fs::remove_file(&temp).ok();
        return moved;
    }
    probe(Step::Renamed);
    if keep != Keep::Cache {
        File::open(folder(path))?.sync_all()?;
    }
    Ok(())
}

fn staged(
    path: &Path,
    temp: &Path,
    bytes: &[u8],
    keep: Keep,
    probe: &dyn Fn(Step),
) -> io::Result<()> {
    let mut file = (OpenOptions::new().write(true).create_new(true))
        .mode(0o600)
        .open(temp)?;
    file.write_all(bytes)?;
    if keep != Keep::Secret
        && let Ok(before) = std::fs::metadata(path)
    {
        file.set_permissions(Permissions::from_mode(before.permissions().mode() & 0o777))?;
    }
    probe(Step::Written);
    if keep != Keep::Cache {
        file.sync_all()?;
        probe(Step::Synced);
    }
    std::fs::rename(temp, path)
}

/// One writer of `path` at a time, for a read, change and write: held
/// until the file returned is dropped. The lock is a file beside `path`,
/// which stays.
pub fn lock(path: &Path) -> io::Result<File> {
    let lock = (OpenOptions::new().read(true).write(true).create(true))
        .truncate(false)
        .mode(0o600)
        .open(beside(path, "lock")?)?;
    flock(&lock, FlockOperation::LockExclusive).map_err(io::Error::from)?;
    Ok(lock)
}
