//! Atomic, fsynced disk store for session pictures (#1592) and journal bridge.
//! Replaces files solely through `writfold_runtime::fs::replace_probed` (#1679).
use super::{is_valid_digest, sha256_hex};
use crate::journal::picture::{PictureLeft, PictureSent, PictureSettled};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use writfold_runtime::fs::{Keep, Step, replace_probed};

/// Journal sink for `picture_sent`, `picture_settled`, and `picture_left`.
pub trait PictureJournal: Send + Sync {
    fn sent(&self, line: &PictureSent) -> Result<(), String>;
    fn settled(&self, line: &PictureSettled) -> Result<(), String>;
    fn left(&self, line: &PictureLeft) -> Result<(), String>;
}

impl PictureJournal for crate::journal::log::Log {
    fn sent(&self, line: &PictureSent) -> Result<(), String> {
        self.picture_sent(line)
    }

    fn settled(&self, line: &PictureSettled) -> Result<(), String> {
        self.picture_settled(line)
    }

    fn left(&self, line: &PictureLeft) -> Result<(), String> {
        self.picture_left(line)
    }
}

/// Stages of [`write_atomic`] observed or fault-injected by durability tests.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WriteStage {
    BeforeWrite,
    Written,
    Synced,
    Renamed,
    AfterDirSync,
}

/// Optional failure-injection / stage-observation hook for store durability tests.
pub type FaultHook = Arc<dyn Fn(WriteStage) -> Result<(), String> + Send + Sync>;

/// Write `bytes` to `dir/<digest>` durably through `writfold_runtime::fs::replace_probed`:
/// temp file (0600) -> write_all -> sync_all -> atomic rename -> sync directory.
pub fn write_atomic(
    dir: &Path,
    digest: &str,
    bytes: &[u8],
    fault: Option<&FaultHook>,
) -> Result<(), String> {
    if !is_valid_digest(digest) {
        return Err("invalid picture digest".to_owned());
    }
    std::fs::create_dir_all(dir)
        .map_err(|why| format!("cannot create picture store {}: {why}", dir.display()))?;
    let target = dir.join(digest);
    if target.is_file() && read_verified(dir, digest).is_some() {
        return Ok(());
    }
    if let Some(hook) = fault {
        hook(WriteStage::BeforeWrite)?;
    }
    let stage_err = std::sync::Mutex::new(None::<String>);
    replace_probed(&target, bytes, Keep::Durable, &|step| {
        let Some(hook) = fault else {
            return;
        };
        let stage = match step {
            Step::Written => WriteStage::Written,
            Step::Synced => WriteStage::Synced,
            Step::Renamed => WriteStage::Renamed,
        };
        if let Err(why) = hook(stage)
            && let Ok(mut slot) = stage_err.lock()
        {
            slot.get_or_insert(why);
        }
    })
    .map_err(|why| format!("cannot store picture {}: {why}", target.display()))?;
    if let Ok(mut slot) = stage_err.lock()
        && let Some(why) = slot.take()
    {
        return Err(why);
    }
    if let Some(hook) = fault {
        hook(WriteStage::AfterDirSync)?;
    }
    Ok(())
}

/// Read `dir/<digest>` and verify its SHA-256 equals `digest`.
/// Missing, unreadable, or tampered files return `None`.
pub fn read_verified(dir: &Path, digest: &str) -> Option<Vec<u8>> {
    if !is_valid_digest(digest) {
        return None;
    }
    let bytes = std::fs::read(dir.join(digest)).ok()?;
    (sha256_hex(&bytes) == digest).then_some(bytes)
}

/// Scan an existing session picture folder to recover stored byte total and digests.
pub fn scan_existing(dir: &Path) -> (u64, BTreeSet<String>) {
    let mut total = 0u64;
    let mut digests = BTreeSet::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (0, digests);
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !is_valid_digest(name) {
            continue;
        }
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
        {
            total = total.saturating_add(meta.len());
            digests.insert(name.to_owned());
        }
    }
    (total, digests)
}
