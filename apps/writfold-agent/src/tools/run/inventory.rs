//! What a work tree holds, before and after one command (#456): each
//! entry's kind, size, permissions and modification time. Comparing the
//! two finds what the command changed. Tested-only observation; what a
//! change means is the proved `native::run::attribute`.
//!
//! The folders Git ignores are not descended (#955): a build holds more
//! entries than the rest of the tree many times over. An inventory says which
//! it left out, and a change there is not looked for.
use super::super::ignored;
use super::unknown::{self, Why};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// More entries than this and the inventory is not complete.
pub const LIMIT: usize = 200_000;

/// One entry as observed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub dir: bool,
    pub len: u64,
    pub mode: u32,
    pub mtime_ns: i128,
    pub ino: u64,
}

/// A tree's entries, and whether every one could be read.
#[derive(Debug, Default)]
pub struct Inventory {
    pub entries: BTreeMap<PathBuf, Entry>,
    pub complete: bool,
    /// The first thing it lacked, when it is not complete (#1065).
    pub why: Option<Why>,
    /// The folders Git ignored when it was taken.
    asked: BTreeSet<PathBuf>,
    /// Those of them it met and did not descend.
    pub left_out: BTreeSet<PathBuf>,
}

impl Inventory {
    /// Whether Git ignored the folder `path` when this was taken.
    pub fn ignores(&self, path: &Path) -> bool {
        self.asked.contains(path)
    }
}

/// The tree before a command: every entry under `root`, by its path relative
/// to it, without what is under the folders Git ignores, up to [`LIMIT`].
pub fn take(root: &Path, kb: &Path) -> Inventory {
    before(root, ask(root, kb))
}

/// The walk that left nothing out, as before #955, for the measurement.
#[cfg(test)]
pub fn whole(root: &Path, limit: usize) -> Inventory {
    walk(root, limit, &mut |_| false)
}

/// The walk of a tree with nothing ignored, up to `limit`.
#[cfg(test)]
pub fn walk_to(root: &Path, limit: usize) -> Inventory {
    walk(root, limit, &mut |_| false)
}

/// The tree when Git did not answer.
#[cfg(test)]
pub fn silent(root: &Path, late: bool) -> Inventory {
    before(root, Err(Why::GitSilent { late }))
}

/// The folders Git ignores, or why it did not say.
fn ask(root: &Path, kb: &Path) -> Result<BTreeSet<PathBuf>, Why> {
    let began = Instant::now();
    ignored::folders(root, kb).ok_or_else(|| Why::GitSilent {
        late: began.elapsed() >= ignored::PATIENCE,
    })
}

/// What Git's silence leaves of an inventory: not complete, and that is the
/// cause, whatever the walk then met with nothing left out.
fn unanswered(out: &mut Inventory, why: Why) {
    out.complete = false;
    out.why = Some(why);
}

/// The tree before a command, given what Git answered. No answer is an
/// inventory that is not complete, never one with nothing ignored.
fn before(root: &Path, asked: Result<BTreeSet<PathBuf>, Why>) -> Inventory {
    let (asked, silent) = match asked {
        Ok(asked) => (asked, None),
        Err(why) => (BTreeSet::new(), Some(why)),
    };
    let mut out = walk(root, LIMIT, &mut |path| asked.contains(path));
    if let Some(why) = silent {
        unanswered(&mut out, why);
    }
    out.asked = asked;
    out
}

/// The tree after it. A folder that was walked before is walked again,
/// whatever the ignore rules say now; one that was not there is left out if
/// Git ignores it now, which is asked only when such a folder is met.
pub fn take_after(root: &Path, kb: &Path, before: &Inventory) -> Inventory {
    let mut fresh: Option<Result<BTreeSet<PathBuf>, Why>> = None;
    let mut out = walk(root, LIMIT, &mut |path| {
        if before.asked.contains(path) {
            return true;
        }
        if before.entries.contains_key(path) {
            return false;
        }
        let now = fresh.get_or_insert_with(|| ask(root, kb));
        now.as_ref().is_ok_and(|now| now.contains(path))
    });
    out.asked = before.asked.clone();
    if let Some(now) = fresh {
        let new = match now {
            Ok(new) => new,
            Err(why) => {
                unanswered(&mut out, why);
                BTreeSet::new()
            }
        };
        let new = new.into_iter();
        out.asked
            .extend(new.filter(|path| !before.entries.contains_key(path)));
    }
    out
}

/// Every entry under `root` up to `limit`: past it the walk stops and the
/// inventory says it is not complete, so a change is then of unknown cause,
/// never silently missed (#456). A folder `leaves` names is noted and
/// neither listed nor descended.
fn walk(root: &Path, limit: usize, leaves: &mut dyn FnMut(&Path) -> bool) -> Inventory {
    let mut out = Inventory {
        complete: true,
        ..Inventory::default()
    };
    let mut todo = vec![PathBuf::new()];
    while let Some(rel) = todo.pop() {
        let listing = match std::fs::read_dir(root.join(&rel)) {
            Ok(listing) => listing,
            Err(why) => {
                unread(&mut out, &rel, &why);
                continue;
            }
        };
        for item in listing {
            let item = match item {
                Ok(item) => item,
                Err(why) => {
                    unread(&mut out, &rel, &why);
                    continue;
                }
            };
            let path = rel.join(item.file_name());
            let meta = match item.metadata() {
                Ok(meta) => meta,
                Err(why) => {
                    unread(&mut out, &path, &why);
                    continue;
                }
            };
            let dir = meta.is_dir();
            if dir && leaves(&path) {
                out.left_out.insert(path);
                continue;
            }
            if out.entries.len() >= limit {
                let (folder, under) = unknown::biggest(out.entries.keys());
                out.complete = false;
                out.why.get_or_insert(Why::Limit {
                    limit,
                    folder,
                    under,
                });
                return out;
            }
            let entry = Entry {
                dir,
                len: if dir { 0 } else { meta.len() },
                mode: meta.mode(),
                mtime_ns: i128::from(meta.mtime()) * 1_000_000_000 + i128::from(meta.mtime_nsec()),
                ino: meta.ino(),
            };
            if dir {
                todo.push(path.clone());
            }
            out.entries.insert(path, entry);
        }
    }
    out
}

/// Note that `path` could not be read.
fn unread(out: &mut Inventory, path: &Path, why: &std::io::Error) {
    out.complete = false;
    out.why.get_or_insert_with(|| Why::Unreadable {
        path: path.to_path_buf(),
        why: why.kind().to_string(),
    });
}

/// The folders either inventory left out, the outermost only.
pub fn unseen(before: &Inventory, after: &Inventory) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    // In order, a folder comes right before what is under it.
    for path in before.left_out.union(&after.left_out) {
        if !out.last().is_some_and(|over| path.starts_with(over)) {
            out.push(path.clone());
        }
    }
    out
}

/// The paths that appeared, vanished or changed between two inventories.
pub fn changed(before: &Inventory, after: &Inventory) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = (after.entries.iter())
        .filter(|(path, entry)| before.entries.get(*path) != Some(entry))
        .map(|(path, _)| path.clone())
        .collect();
    out.extend(
        (before.entries.keys())
            .filter(|path| !after.entries.contains_key(*path))
            .cloned(),
    );
    // A directory's own time moves whenever an entry in it does; its
    // entries say what changed.
    out.retain(|path| {
        !(after.entries.get(path).is_some_and(|e| e.dir)
            && before.entries.get(path).is_some_and(|e| e.dir))
    });
    out.sort();
    out
}

/// The inventory the last command left, and how many writes the session
/// had made then (#536). A read-only command runs in a tree bound
/// read-only, and nothing the session did since has touched it, so the
/// last inventory stands for the tree before the command: one walk, after,
/// instead of two. Anything else walks twice, as before.
#[derive(Default)]
pub struct Known {
    last: Mutex<Option<(Arc<Inventory>, u64)>>,
    /// What the files held, to tell a rewrite from a change (#955).
    pub digests: super::bytes::Digests,
    /// The repositories in the tree this session has kept read-only (#1337).
    pub kept: super::repos::Session,
    /// A result of this session has said why changes were unknown, in full.
    pub told: std::sync::atomic::AtomicBool,
    /// The lines that are the same from result to result (#1583).
    pub once: super::said::Once,
}

impl Known {
    /// The tree before a command: the last inventory when `read_only`, no
    /// write was made since and Git ignores the same folders (`true`: a
    /// difference found later has an unknown cause, since someone else may
    /// have made it between the two commands), else a fresh walk (`false`).
    pub fn before(
        &self,
        (root, kb): (&Path, &Path),
        writes: u64,
        read_only: bool,
    ) -> (Arc<Inventory>, bool) {
        let asked = ask(root, kb);
        let last = self.last.lock().ok().and_then(|held| held.clone());
        match last {
            Some((inventory, at))
                if read_only
                    && at == writes
                    && inventory.complete
                    && asked.as_ref().ok() == Some(&inventory.asked) =>
            {
                (inventory, true)
            }
            _ => (Arc::new(before(root, asked)), false),
        }
    }

    /// Remember the tree as the command left it.
    pub fn keep(&self, inventory: Arc<Inventory>, writes: u64) {
        if let Ok(mut held) = self.last.lock() {
            *held = Some((inventory, writes));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use writfold_runtime::testdir::Dir;

    #[test]
    fn a_read_only_command_reuses_the_last_inventory_until_something_was_written() {
        let guard = Dir::new("known");
        assert!(guard.is_ok());
        let Ok(root) = guard else { return };
        assert!(std::fs::write(root.join("a"), "x").is_ok());
        let known = Known::default();
        let at = (root.path(), root.path());
        let (first, cached) = known.before(at, 0, true);
        assert!(!cached);
        known.keep(Arc::clone(&first), 0);
        let (again, cached) = known.before(at, 0, true);
        assert!(cached && Arc::ptr_eq(&first, &again));
        assert!(!known.before(at, 0, false).1, "a writer walks");
        assert!(!known.before(at, 1, true).1, "a write moved the tree");
    }

    fn tree(name: &str, files: usize) -> Result<Dir, std::io::Error> {
        let root = Dir::new(&format!("walk-{name}"))?;
        for d in 0..files / 100 {
            let dir = root.join(format!("target/d{d}"));
            std::fs::create_dir_all(&dir)?;
            for f in 0..100 {
                std::fs::write(dir.join(format!("f{f}")), "x")?;
            }
        }
        Ok(root)
    }

    #[test]
    fn a_walk_past_its_limit_stops_and_says_it_is_not_complete() -> Result<(), std::io::Error> {
        let root = tree("limit", 1_000)?;
        let whole = walk(&root, 100_000, &mut |_| false);
        assert!(whole.complete, "a tree under the limit is whole");
        let cut = walk(&root, 500, &mut |_| false);
        assert!(!cut.complete && cut.entries.len() <= 500);
        Ok(())
    }
}
