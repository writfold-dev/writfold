//! Removing what nothing uses beside the index (#1226), and listing what
//! is there for `index status`.
//!
//! A sweep is only for a process that holds the build lock. Every process
//! that makes a `.kb-tmp-` file holds that lock, so each such file is a
//! dead process's, whatever process ids look like from here. An index file
//! goes under its own write lock only, which a build holds from before its
//! file has its name until the pointer names it. What this version cannot
//! ask the kernel about goes when nothing has written it for seven days:
//! the index files of another build and of versions before the pointer,
//! those versions' temporaries, and the files of a process that holds no
//! build lock ([`Place::scratch`]).
use super::place::{Place, hold, remove};
use std::path::Path;
use std::time::Duration;

/// How long nothing has written a file that this version does not own
/// before a sweep takes it.
const UNUSED: Duration = Duration::from_secs(7 * 24 * 3600);

/// Temporaries of versions before the pointer (nobody else removes them
/// once every process has updated), and of processes without the build
/// lock.
const AGED: [&str; 6] = [
    ".kb-rebuild-",
    ".kb-verify-",
    ".kb-copy-",
    ".kb-shape-",
    ".kb-check-",
    ".kb-scratch-",
];

/// Another index file beside the current one, for `index status`.
pub struct Other {
    pub name: String,
    pub bytes: u64,
    /// Seconds since it was last written.
    pub idle: u64,
}

impl Place {
    /// Remove what nothing uses; see the module for who may call it and
    /// what goes when. An index file that is busy stays for the next
    /// sweep.
    pub fn sweep(&self) {
        let current = self.current();
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let (path, name) = (entry.path(), entry.file_name());
            let name = name.to_string_lossy();
            if name.starts_with(".kb-tmp-") {
                remove(&path);
            } else if AGED.iter().any(|old| name.starts_with(old)) {
                if unused(&path) {
                    remove(&path);
                }
            } else if self.ours(&name) {
                if current.as_deref() != Some(path.as_path()) {
                    unlink_locked(&path);
                }
            } else if !name.starts_with(self.root.as_str()) {
            } else if let Some(database) = name.strip_suffix("-journal") {
                // The journal of an index file that is gone: no file can
                // get that name again, so nothing will read it.
                if database.ends_with(".sqlite") && !self.dir.join(database).exists() {
                    remove(&path);
                }
            } else if name.ends_with(".sqlite") && unused(&path) && unlink_locked(&path) {
                // Another build's pointer goes with the file it names.
                let pointer = (name.strip_suffix(".sqlite"))
                    .and_then(|n| n.split_once('.'))
                    .map(|(stem, _)| self.dir.join(format!("{stem}.current")));
                if let Some(pointer) = pointer
                    && std::fs::read_to_string(&pointer).is_ok_and(|t| t.trim_end() == name)
                {
                    remove(&pointer);
                }
            }
        }
    }

    /// The other index files of this root: of another build, of a version
    /// before the pointer, or not yet swept.
    pub fn others(&self) -> Vec<Other> {
        let current = self.current();
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with(self.root.as_str())
                || !name.ends_with(".sqlite")
                || current.as_deref() == Some(entry.path().as_path())
            {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let idle = meta
                .modified()
                .ok()
                .and_then(|at| at.elapsed().ok())
                .map_or(0, |age| age.as_secs());
            found.push(Other {
                name,
                bytes: meta.len(),
                idle,
            });
        }
        found.sort_by(|a, b| a.name.cmp(&b.name));
        found
    }
}

/// Whether nothing has written `path` for [`UNUSED`].
fn unused(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| at.elapsed().ok())
        .is_some_and(|age| age > UNUSED)
}

/// Unlink an index file under its own write lock, if that is free now.
fn unlink_locked(path: &Path) -> bool {
    match hold(path, Duration::ZERO) {
        Ok(held) => {
            remove(path);
            drop(held);
            true
        }
        Err(_) => false,
    }
}
