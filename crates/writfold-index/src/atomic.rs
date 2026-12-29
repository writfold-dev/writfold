//! The write protocol (design section 8.4). Under one per-KB lock, each
//! operation writes its bytes to a dot-named temporary file beside the
//! target (or a staged directory in the Git directory), syncs it, re-checks
//! what it replaces, publishes by `link` (create-new), `rename` (replace)
//! or a directory `rename`, and syncs the parent directory. A reader, or a
//! process killed at any step, sees the old complete bytes or the new
//! complete bytes, never a part. Leftover temporary files are dot-named,
//! end in `.tmp` and are never inputs.
mod types;
use crate::error::{KbError, Result};
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
pub use types::{Check, Op, Probe, Step, no_probe};

static NEXT: AtomicU64 = AtomicU64::new(0);
/// How long a writer waits for another to release the KB write lock.
const LOCK_WAIT: Duration = Duration::from_secs(2);

/// The per-KB write lock, an advisory lock on a local file in the Git
/// directory. Released when dropped (and by the kernel when the process
/// dies).
pub struct Lock {
    file: File,
}

impl Lock {
    pub fn acquire(state: &Path) -> Result<Self> {
        Self::within(state, LOCK_WAIT)
    }

    /// The lock, or a refusal once `wait` has passed.
    pub fn within(state: &Path, wait: Duration) -> Result<Self> {
        std::fs::create_dir_all(state)?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(state.join("kb-write.lock"))?;
        let deadline = Instant::now() + wait;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Self { file }),
                Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(std::fs::TryLockError::WouldBlock) => {
                    return Err(KbError::Refused(
                        "another writer holds the KB write lock; try again".into(),
                    ));
                }
                Err(std::fs::TryLockError::Error(error)) => return Err(error.into()),
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "Drop cannot fail; close releases the lock"
        )]
        let _ = self.file.unlock();
    }
}

/// SHA-256 of some bytes, as lower-case hex.
pub use writfold_sources::snapshot::sha256_hex as digest;

fn temporary_name() -> String {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!(".writfold-kb-{}-{n}.tmp", std::process::id())
}

pub fn sync_dir(dir: &Path) -> Result<()> {
    crate::files::synced(dir)?;
    Ok(())
}

pub fn conflict(what: String) -> KbError {
    KbError::Refused(format!("write conflict: {what}"))
}

/// Remove a temporary file after an error; the error is what is reported.
/// (A simulated or real crash does not come through here: its leftovers
/// are dot-named `.tmp` files, as the module comment says.)
fn discard(path: &Path) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "best-effort cleanup; the original error is reported"
    )]
    let _ = std::fs::remove_file(path);
}

/// A synced temporary file awaiting atomic publication or explicit discard
/// (`TAU-R006`, Sovel A17/A18). Every normal and `?` path must finish it via
/// [`Self::publish_create`], [`Self::publish_replace`], or [`Self::discard`].
#[tauten::must_finish]
struct StagedFile {
    path: PathBuf,
}

impl StagedFile {
    fn publish_create(self, target: &Path, label: &str, probe: Probe) -> Result<()> {
        let Self { path } = self;
        probe(Step::Rechecked);
        let linked = std::fs::hard_link(&path, target);
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort cleanup; link decides"
        )]
        let _ = std::fs::remove_file(&path);
        match linked {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                Err(conflict(format!("{label} already exists")))
            }
            other => {
                other?;
                Ok(())
            }
        }
    }

    fn publish_replace(
        self,
        target: &Path,
        label: &str,
        expected: &str,
        probe: Probe,
    ) -> Result<()> {
        let Self { path } = self;
        let now = crate::files::whole(target).unwrap_or_default();
        if digest(&now) != expected {
            discard(&path);
            return Err(conflict(format!("{label} changed since it was read")));
        }
        probe(Step::Rechecked);
        if let Err(error) = std::fs::rename(&path, target) {
            discard(&path);
            return Err(error.into());
        }
        Ok(())
    }
}

/// A synced temporary file in `dir`.
fn temporary(dir: &Path, bytes: &[u8], probe: Probe) -> Result<StagedFile> {
    temporary_with(dir, probe, |file| file.write_all(bytes))
}

/// [`temporary`], with `fill` writing the bytes. The file is removed when
/// writing or syncing it fails.
fn temporary_with(
    dir: &Path,
    probe: Probe,
    fill: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<StagedFile> {
    let path = dir.join(temporary_name());
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    if let Err(error) = fill(&mut file) {
        discard(&path);
        return Err(error.into());
    }
    probe(Step::TempWritten);
    if let Err(error) = file.sync_all() {
        discard(&path);
        return Err(error.into());
    }
    probe(Step::TempSynced);
    Ok(StagedFile { path })
}

fn parent(path: &Path) -> Result<&Path> {
    path.parent()
        .ok_or_else(|| KbError::Usage(format!("{} has no parent", path.display())))
}

/// Make the missing directories above `path`, syncing each new one's parent.
fn directories(root: &Path, path: &Path) -> Result<()> {
    let dir = parent(path)?;
    if dir.is_dir() {
        return Ok(());
    }
    if dir == root {
        return Err(KbError::Usage("the KB root is missing".into()));
    }
    directories(root, dir)?;
    std::fs::create_dir(dir)?;
    sync_dir(parent(dir)?)
}

/// Check every guard before any byte is written.
fn check(root: &Path, op: &Op) -> Result<()> {
    match op {
        Op::Create { path, .. } | Op::CreateDir { path, .. } => {
            if root.join(path).symlink_metadata().is_ok() {
                return Err(conflict(format!("{path} already exists")));
            }
        }
        Op::Replace { path, expected, .. } | Op::Remove { path, expected } => {
            let now = crate::files::whole(root.join(path)).map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    conflict(format!("{path} is gone"))
                } else {
                    conflict(format!("{path} cannot be read: {e}"))
                }
            })?;
            if digest(&now) != *expected {
                return Err(conflict(format!("{path} changed since it was read")));
            }
        }
        Op::AbsentPrefix { dir, prefix, what } => {
            let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
                return Ok(());
            };
            for entry in entries {
                let name = entry?.file_name().to_string_lossy().into_owned();
                if name.starts_with(prefix.as_str()) {
                    return Err(conflict(format!("{what} already exists as {dir}/{name}")));
                }
            }
        }
        Op::Check(check) => check.run(root)?,
    }
    Ok(())
}

/// Publish one operation.
fn publish(root: &Path, staging: &Path, op: &Op, probe: Probe) -> Result<()> {
    match op {
        Op::AbsentPrefix { .. } | Op::Check(_) => Ok(()),
        Op::Create { path, bytes } => {
            let target = root.join(path);
            directories(root, &target)?;
            let dir = parent(&target)?;
            let staged = temporary(dir, bytes, probe)?;
            staged.publish_create(&target, path, probe)?;
            probe(Step::Published);
            sync_dir(dir)?;
            probe(Step::DirSynced);
            Ok(())
        }
        Op::Replace {
            path,
            expected,
            bytes,
        } => {
            let target = root.join(path);
            let dir = parent(&target)?;
            let staged = temporary(dir, bytes, probe)?;
            staged.publish_replace(&target, path, expected, probe)?;
            probe(Step::Published);
            sync_dir(dir)?;
            probe(Step::DirSynced);
            Ok(())
        }
        Op::Remove { path, expected } => {
            let target = root.join(path);
            let dir = parent(&target)?;
            let now = crate::files::whole(&target).unwrap_or_default();
            if digest(&now) != *expected {
                return Err(conflict(format!("{path} changed since it was read")));
            }
            probe(Step::Rechecked);
            std::fs::remove_file(&target)?;
            probe(Step::Published);
            sync_dir(dir)?;
            probe(Step::DirSynced);
            Ok(())
        }
        Op::CreateDir { path, files } => create_dir(root, staging, path, files, probe),
    }
}

/// Stage a directory with its files in the Git directory, then rename it
/// into place: the KB sees no directory, or all of it. The staged copy is
/// removed when any step before the rename fails.
fn create_dir(
    root: &Path,
    staging: &Path,
    path: &str,
    files: &[(String, Vec<u8>)],
    probe: Probe,
) -> Result<()> {
    std::fs::create_dir_all(staging)?;
    let stage = staging.join(temporary_name());
    std::fs::create_dir(&stage)?;
    let target = root.join(path);
    if let Err(error) = stage_and_publish(root, &stage, &target, path, files, probe) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort cleanup; the original error is reported"
        )]
        let _ = std::fs::remove_dir_all(&stage);
        return Err(error);
    }
    probe(Step::Published);
    sync_dir(parent(&target)?)?;
    probe(Step::DirSynced);
    Ok(())
}

/// Fill `stage` and rename it to `target`; on `Err` the stage is still
/// the caller's to remove.
fn stage_and_publish(
    root: &Path,
    stage: &Path,
    target: &Path,
    path: &str,
    files: &[(String, Vec<u8>)],
    probe: Probe,
) -> Result<()> {
    for (name, bytes) in files {
        if let Some(dir) = name.strip_suffix('/') {
            std::fs::create_dir_all(stage.join(dir))?;
            continue;
        }
        let file = stage.join(name);
        std::fs::create_dir_all(parent(&file)?)?;
        let mut out = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        sync_dir(parent(&file)?)?;
    }
    probe(Step::TempWritten);
    sync_dir(stage)?;
    probe(Step::TempSynced);
    directories(root, target)?;
    if target.symlink_metadata().is_ok() {
        return Err(conflict(format!("{path} already exists")));
    }
    probe(Step::Rechecked);
    std::fs::rename(stage, target)?;
    Ok(())
}

/// Apply `ops` under the KB write lock held in `state`.
pub fn apply(root: &Path, state: &Path, ops: &[Op], probe: Probe) -> Result<()> {
    let lock = Lock::acquire(state)?;
    probe(Step::Locked);
    apply_held(root, state, ops, probe, &lock)?;
    drop(lock);
    probe(Step::Unlocked);
    Ok(())
}

/// Apply `ops` while the caller holds the KB write lock (the edit adapter
/// holds it across its worktree writes and its receipt).
pub fn apply_held(root: &Path, state: &Path, ops: &[Op], probe: Probe, _held: &Lock) -> Result<()> {
    for op in ops {
        check(root, op)?;
    }
    let staging = state.join("staging");
    for op in ops {
        publish(root, &staging, op, probe)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
