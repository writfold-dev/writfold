//! What Git says of a file a read returns (#532), kept only while it is
//! still true: the commit a clean tracked file is read at, else `worktree`.
//!
//! An answer is kept per file, with what was true when Git gave it: the
//! `HEAD` file, the branch ref it names, `packed-refs`, the index (each by
//! mtime, ctime, size and inode) and the file itself the same way. Every
//! read looks at those again, and an answer whose evidence differs is
//! dropped and asked of Git anew, so an outside edit, commit or checkout
//! is seen by the very next read.
use super::pinned_at;
use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};
use writfold_runtime::git::start::{self, Does};

/// What a stat said: change and modify times, size, inode and device.
type Stamp = Option<(i64, i64, i64, i64, u64, u64, u64)>;

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::symlink_metadata(path).ok()?;
    Some((
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ctime(),
        meta.ctime_nsec(),
        meta.len(),
        meta.ino(),
        meta.dev(),
    ))
}

/// The repository's state: what makes every answer stale at once.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Repo {
    head: String,
    head_stamp: Stamp,
    branch: Stamp,
    packed: Stamp,
    index: Stamp,
}

#[derive(Debug)]
struct Dirs {
    git: PathBuf,
    common: PathBuf,
}

#[derive(Debug, Default)]
struct Held {
    dirs: Option<Dirs>,
    repo: Option<Repo>,
    /// A file's answer and the file's stamp when it was given.
    files: BTreeMap<String, (Stamp, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct Pins {
    held: Arc<Mutex<Held>>,
    /// How many times Git was asked for work-tree pins.
    asked: Arc<AtomicU64>,
    /// How many times `read git:REV:PATH` started Git (#1743).
    git_starts: Arc<AtomicU64>,
}

fn dirs(tree: &Path) -> Option<Dirs> {
    let out = start::operator(tree, Does::Reads, "rev-parse")
        .ok()?
        .args(["--absolute-git-dir", "--git-common-dir"])
        .output()
        .ok()
        .filter(|out| out.status.success())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut lines = text.lines();
    let git = PathBuf::from(lines.next()?);
    let common = lines.next()?;
    let common = if Path::new(common).is_absolute() {
        PathBuf::from(common)
    } else {
        tree.join(common)
    };
    Some(Dirs { git, common })
}

fn repo(dirs: &Dirs) -> Repo {
    let head_file = dirs.git.join("HEAD");
    let head = std::fs::read_to_string(&head_file).unwrap_or_default();
    let branch = head
        .strip_prefix("ref: ")
        .map(|name| stamp(&dirs.common.join(name.trim())));
    Repo {
        head_stamp: stamp(&head_file),
        branch: branch.unwrap_or(None),
        packed: stamp(&dirs.common.join("packed-refs")),
        index: stamp(&dirs.git.join("index")),
        head,
    }
}

impl Pins {
    /// How many times Git was asked for work-tree pins.
    #[cfg(test)]
    pub fn asked(&self) -> u64 {
        self.asked.load(Ordering::Relaxed)
    }

    /// Record one Git invocation from `read git:REV:PATH`.
    pub(super) fn note_git(&self) {
        self.git_starts.fetch_add(1, Ordering::Relaxed);
    }

    /// How many times `read git:REV:PATH` started Git on this tool instance.
    #[cfg(test)]
    pub fn git_starts(&self) -> u64 {
        self.git_starts.load(Ordering::Relaxed)
    }

    /// The commit `path` (relative to the tree) is pinned to, else
    /// `worktree`: [`pinned_at`]'s answer, from the cache when the
    /// repository and the file are as they were at the answer.
    pub fn at(&self, tree: &Path, path: &str) -> String {
        let Ok(mut held) = self.held.lock() else {
            return pinned_at(tree, path);
        };
        if held.dirs.is_none() {
            held.dirs = dirs(tree);
        }
        let Some(now) = held.dirs.as_ref().map(repo) else {
            return pinned_at(tree, path);
        };
        if held.repo.as_ref() != Some(&now) {
            held.files.clear();
            held.repo = Some(now);
        }
        let file = stamp(&tree.join(path));
        if let Some((was, pin)) = held.files.get(path)
            && *was == file
        {
            return pin.clone();
        }
        self.asked.fetch_add(1, Ordering::Relaxed);
        let pin = pinned_at(tree, path);
        held.files.insert(path.to_owned(), (file, pin.clone()));
        pin
    }
}
