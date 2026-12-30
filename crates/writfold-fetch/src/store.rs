//! The store's files: the snapshot layout `observe --snapshot` writes. A
//! stored copy is found by reading the records (first and confirmation) under
//! `snapshots/`; nothing else is indexed. Writes are create-new only.
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use writfold_core::crawl::Held;
use writfold_sources::snapshot::{
    NotTaken, SUFFIX, Snapshot, parse_record_name, report_name, sha256_hex,
};

/// A copy in the store whose bytes match its record.
pub struct Stored {
    pub record: Snapshot,
    /// The record's `taken`, as seconds.
    pub seen: i64,
    /// The body's path relative to the store.
    pub rel: String,
    /// Whether this entry came from a confirmation record.
    pub confirmed: bool,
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

/// The newest stored copy of `locator` (across first and confirmation records)
/// that a reader at `now` takes and whose bytes match its record, and whether
/// a record of it was left out for being dated after `now`.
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
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        let seen = match record.taken_for_record(&name, now) {
            Ok(seen) => seen,
            Err(why) => {
                ahead |= why == NotTaken::Ahead;
                continue;
            }
        };
        let body = path.with_file_name(&record.file);
        if !fs::symlink_metadata(&body).is_ok_and(|m| m.is_file())
            || !fs::read(&body).is_ok_and(|b| sha256_hex(&b) == record.sha256)
        {
            continue;
        }
        let confirmed = parse_record_name(&name).is_some_and(|r| r.is_confirmation());
        let rel = body.strip_prefix(store).map_or_else(
            |_| record.file.clone(),
            |r| r.to_string_lossy().into_owned(),
        );
        let better = best
            .as_ref()
            .is_none_or(|b| seen > b.seen || (seen == b.seen && (confirmed || !b.confirmed)));
        if better {
            best = Some(Stored {
                record,
                seen,
                rel,
                confirmed,
            });
        }
    }
    (best, ahead)
}

/// The newest valid record (first or confirmation) beside a specific copy
/// `body_path`, matching its bytes.
pub fn newest_beside(body_path: &Path, now: i64) -> Option<Snapshot> {
    let base = body_path.file_name()?.to_string_lossy();
    let dir = body_path.parent()?;
    let bytes = fs::read(body_path).ok()?;
    let sha = sha256_hex(&bytes);
    let mut best: Option<(i64, bool, Snapshot)> = None;
    let mut files = entries(dir, false);
    files.sort();
    for path in files {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        let Some(parsed) = parse_record_name(&name) else {
            continue;
        };
        if parsed.file() != base.as_ref() {
            continue;
        }
        let Some(record) = fs::read(&path).ok().and_then(|b| Snapshot::parse(&b)) else {
            continue;
        };
        if record.sha256 != sha {
            continue;
        }
        let Ok(seen) = record.taken_for_record(&name, now) else {
            continue;
        };
        let conf = parsed.is_confirmation();
        if best
            .as_ref()
            .is_none_or(|(s, c, _)| seen > *s || (seen == *s && (conf || !*c)))
        {
            best = Some((seen, conf, record));
        }
    }
    best.map(|(_, _, r)| r)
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

/// Write a `writfold-crawl-report/2` file create-new into `<store>/reports/`.
/// Uses `<started>-<8hex>.json`, adding a monotonically sorting two-digit
/// suffix (`01`..`99`) if another run started in the same second.
pub fn write_report(
    store: &Path,
    started: &str,
    config_digest: &str,
    bytes: &[u8],
) -> Result<PathBuf, String> {
    let base = report_name(started, config_digest)
        .ok_or_else(|| "could not derive report filename".to_owned())?;
    let dir = store.join("reports");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let first = dir.join(&base);
    match create_new_checked(&first, bytes) {
        Ok(true) => return Ok(first),
        Ok(false) => {}
        Err(why) => return Err(why),
    }
    let stem = base.strip_suffix(".json").unwrap_or(&base);
    for seq in 1u32..=99 {
        let candidate = dir.join(format!("{stem}{seq:02}.json"));
        if create_new_checked(&candidate, bytes)? {
            return Ok(candidate);
        }
    }
    Err(format!(
        "{}: too many reports in the same second",
        dir.display()
    ))
}

fn create_new_checked(path: &Path, bytes: &[u8]) -> Result<bool, String> {
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => {
            file.write_all(bytes)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}
