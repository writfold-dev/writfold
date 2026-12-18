//! What a work tree holds, before and after one command (#456): each
//! entry's kind, size, permissions and modification time. Comparing the
//! two finds what the command changed. Tested-only observation; what a
//! change means is the proved `native::run::attribute`.
use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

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

/// Every entry under `root`, by its path relative to `root`.
pub fn take(root: &Path) -> Inventory {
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
            if out.entries.len() >= LIMIT {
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
