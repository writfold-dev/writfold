//! Whether a file a command touched holds the bytes it held before (#955):
//! a tool that rewrites its snapshots moves their times and inodes, and
//! changes nothing. The inventory's length, mode, time and inode decide
//! what is read: a file is digested once, and again only when they move. A
//! file with no digest is listed as changed, so the list can name too much
//! and never too little.
use super::inventory::{Entry, Inventory};
use sha2::{Digest as _, Sha256};
use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A larger file is not digested.
const FILE: u64 = 1 << 20;
/// The most one command reads ahead of itself.
const AHEAD: u64 = 64 << 20;
/// A file written this shortly before it was read may be written again
/// without its time moving, so its digest is read again the next time.
const SETTLED: Duration = Duration::from_secs(1);

struct Held {
    entry: Entry,
    digest: [u8; 32],
    settled: bool,
}

/// The session's digests, by the file's absolute path.
#[derive(Default)]
pub struct Digests(Mutex<BTreeMap<PathBuf, Held>>);

/// A regular file small enough to digest: nothing else is opened.
fn wanted(entry: &Entry) -> bool {
    !entry.dir && entry.mode & 0o170_000 == 0o100_000 && entry.len <= FILE
}

/// The digest of the file at `path`, if it is still what `entry` says.
fn read(path: &Path, entry: &Entry) -> Option<Held> {
    let file = std::fs::symlink_metadata(path).ok()?;
    if !file.is_file() || file.len() != entry.len {
        return None;
    }
    let mut bytes = Vec::new();
    let mut open = std::fs::File::open(path).ok()?.take(FILE.saturating_add(1));
    open.read_to_end(&mut bytes).ok()?;
    let written = i128::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos(),
    );
    let age = written.ok()?.saturating_sub(entry.mtime_ns);
    Some(Held {
        entry: entry.clone(),
        digest: Sha256::digest(&bytes).into(),
        settled: age > i128::try_from(SETTLED.as_nanos()).ok()?,
    })
}

impl Digests {
    /// Retrieve the held before-digest for `path` if it matches `entry` (#1740).
    pub fn before_digest(&self, path: &Path, entry: &Entry) -> Option<[u8; 32]> {
        let held = self.0.lock().ok()?;
        held.get(path)
            .filter(|old| old.entry == *entry)
            .map(|old| old.digest)
    }

    /// Before a command that could write: digest what `tree` holds that has
    /// no digest yet, up to [`AHEAD`] bytes.
    pub fn before(&self, tree: &Path, inventory: &Inventory) {
        let Ok(mut held) = self.0.lock() else {
            return;
        };
        let mut left = AHEAD;
        for (relative, entry) in &inventory.entries {
            let path = tree.join(relative);
            let known = held.get(&path);
            if !wanted(entry) || known.is_some_and(|k| k.settled && k.entry == *entry) {
                continue;
            }
            let Some(rest) = left.checked_sub(entry.len) else {
                held.remove(&path);
                continue;
            };
            left = rest;
            match read(&path, entry) {
                Some(found) => held.insert(path, found),
                None => held.remove(&path),
            };
        }
    }

    /// Take out of `changed` the files that hold the bytes they held, and
    /// say how many there were.
    pub fn unchanged(
        &self,
        tree: &Path,
        (before, after): (&Inventory, &Inventory),
        changed: &mut Vec<PathBuf>,
    ) -> usize {
        let Ok(mut held) = self.0.lock() else {
            return 0;
        };
        let listed = changed.len();
        changed.retain(|relative| {
            let (Some(was), Some(is)) = (before.entries.get(relative), after.entries.get(relative))
            else {
                return true;
            };
            let path = tree.join(relative);
            let Some(old) = held.get(&path).filter(|old| old.entry == *was) else {
                return true;
            };
            if !wanted(is) || (was.len, was.mode) != (is.len, is.mode) {
                return true;
            }
            let Some(new) = read(&path, is) else {
                return true;
            };
            let same = new.digest == old.digest;
            held.insert(path, new);
            !same
        });
        listed.saturating_sub(changed.len())
    }
}

#[cfg(test)]
mod tests;
