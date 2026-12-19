//! What a work tree holds, before and after one command (#456): each
//! entry's kind, size, permissions and modification time. Comparing the
//! two finds what the command changed. Tested-only observation; what a
//! change means is the proved `native::run::attribute`.
use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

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
}

/// Every entry under `root`, by its path relative to `root`, up to `LIMIT`.
pub fn take(root: &Path) -> Inventory {
    take_within(root, LIMIT)
}

/// The same, up to `limit` entries: past it the walk stops and the
/// inventory says it is not complete, so a change is then of unknown
/// cause, never silently missed (#456).
pub fn take_within(root: &Path, limit: usize) -> Inventory {
    let mut out = Inventory {
        entries: BTreeMap::new(),
        complete: true,
    };
    let mut todo = vec![PathBuf::new()];
    while let Some(rel) = todo.pop() {
        let Ok(listing) = std::fs::read_dir(root.join(&rel)) else {
            out.complete = false;
            continue;
        };
        for item in listing {
            let Ok(item) = item else {
                out.complete = false;
                continue;
            };
            let Ok(meta) = item.metadata() else {
                out.complete = false;
                continue;
            };
            if out.entries.len() >= limit {
                out.complete = false;
                return out;
            }
            let path = rel.join(item.file_name());
            let dir = meta.is_dir();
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
pub struct Known(Mutex<Option<(Arc<Inventory>, u64)>>);

impl Known {
    /// The tree before a command: the last inventory when `read_only` and
    /// no write was made since (`true`: a difference found later has an
    /// unknown cause, since someone else may have made it between the two
    /// commands), else a fresh walk (`false`).
    pub fn before(&self, root: &Path, writes: u64, read_only: bool) -> (Arc<Inventory>, bool) {
        let last = self.0.lock().ok().and_then(|held| held.clone());
        match last {
            Some((inventory, at)) if read_only && at == writes && inventory.complete => {
                (inventory, true)
            }
            _ => (Arc::new(take(root)), false),
        }
    }

    /// Remember the tree as the command left it.
    pub fn keep(&self, inventory: Arc<Inventory>, writes: u64) {
        if let Ok(mut held) = self.0.lock() {
            *held = Some((inventory, writes));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_only_command_reuses_the_last_inventory_until_something_was_written() {
        let root = std::env::temp_dir().join(format!("writfold-known-{}", std::process::id()));
        let made =
            std::fs::create_dir_all(&root).and_then(|()| std::fs::write(root.join("a"), "x"));
        assert!(made.is_ok());
        let known = Known::default();
        let (first, cached) = known.before(&root, 0, true);
        assert!(!cached);
        known.keep(Arc::clone(&first), 0);
        let (again, cached) = known.before(&root, 0, true);
        assert!(cached && Arc::ptr_eq(&first, &again));
        assert!(!known.before(&root, 0, false).1, "a writer walks");
        assert!(!known.before(&root, 1, true).1, "a write moved the tree");
        assert!(std::fs::remove_dir_all(&root).is_ok());
    }

    fn tree(name: &str, files: usize) -> Result<PathBuf, std::io::Error> {
        let root =
            std::env::temp_dir().join(format!("writfold-walk-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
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
        let whole = take_within(&root, 100_000);
        assert!(whole.complete, "a tree under the limit is whole");
        let cut = take_within(&root, 500);
        assert!(!cut.complete && cut.entries.len() <= 500);
        std::fs::remove_dir_all(&root)
    }
}
