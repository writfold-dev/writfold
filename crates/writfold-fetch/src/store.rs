//! The store's files: the snapshot layout `observe --snapshot` writes. A
//! stored copy is found by reading the records under `snapshots/`; nothing
//! else is indexed. Writes are create-new only.
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use writfold_core::crawl::Held;
use writfold_sources::instant;
use writfold_sources::snapshot::{NotTaken, SUFFIX, Snapshot, sha256_hex};

/// A copy in the store whose bytes match its record.
pub struct Stored {
    pub record: Snapshot,
    /// The record's `taken`, as seconds.
    pub seen: i64,
    /// The body's path relative to the store.
    pub rel: String,
}

/// The entries of `dir` of one sort, read without following a link: a
/// linked folder, record or file is not in the store.
fn entries(dir: &Path, folders: bool) -> Vec<PathBuf> {
    let Ok(found) = fs::read_dir(dir) else {
        return Vec::new();
    };
    found
        .flatten()
        .filter(|e| {
            e.file_type()
                .is_ok_and(|t| if folders { t.is_dir() } else { t.is_file() })
        })
        .map(|e| e.path())
        .collect()
}

fn records(store: &Path) -> Vec<PathBuf> {
    let root = store.join("snapshots");
    if !fs::symlink_metadata(&root).is_ok_and(|m| m.is_dir()) {
        return Vec::new();
    }
    let mut out: Vec<PathBuf> = entries(&root, true)
        .iter()
        .flat_map(|dir| entries(dir, false))
        .filter(|file| file.to_string_lossy().ends_with(SUFFIX))
        .collect();
    out.sort();
    out
}

/// The newest stored copy of `locator` that a reader at `now` takes and
/// whose bytes match its record, and whether a record of it was left out
/// for being dated after `now`.
pub fn newest(store: &Path, locator: &str, now: i64) -> (Option<Stored>, bool) {
    let mut best: Option<Stored> = None;
    let mut ahead = false;
    for path in records(store) {
        let Some(record) = fs::read(&path).ok().and_then(|b| Snapshot::parse(&b)) else {
            continue;
        };
        if record.locator != locator || record.status != "ok" {
            continue;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let beside = name.as_deref().and_then(|n| n.strip_suffix(SUFFIX));
        match beside.map(|beside| record.taken_beside(beside, now)) {
            Some(Ok(())) => {}
            Some(Err(why)) => {
                ahead |= why == NotTaken::Ahead;
                continue;
            }
            None => continue,
        }
        let Some(seen) = instant::parse(&record.taken) else {
            continue;
        };
        let body = path.with_file_name(&record.file);
        if !fs::symlink_metadata(&body).is_ok_and(|m| m.is_file())
            || !fs::read(&body).is_ok_and(|b| sha256_hex(&b) == record.sha256)
        {
            continue;
        }
        let rel = body.strip_prefix(store).map_or_else(
            |_| record.file.clone(),
            |r| r.to_string_lossy().into_owned(),
        );
        if best.as_ref().is_none_or(|b| seen >= b.seen) {
            best = Some(Stored { record, seen, rel });
        }
    }
    (best, ahead)
}

/// What `path` holds against the bytes about to be written there.
pub fn held(path: &Path, bytes: &[u8]) -> Result<Held, String> {
    match fs::read(path) {
        Ok(there) if there == bytes => Ok(Held::Same),
        Ok(_) => Ok(Held::Other),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Held::Absent),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Write `bytes` to a path that does not exist, in one buffer.
pub fn create_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(bytes)
        .map_err(|e| format!("{}: {e}", path.display()))
}
