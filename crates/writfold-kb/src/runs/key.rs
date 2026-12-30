//! The run a key names (#244, RFC 2026-11-29-run-records): the open runs
//! whose sidecar carries `key`, read from the files (never the index), and
//! the decision, which is the proved [`writfold_core::runs::keyed`] (law R:
//! none, one, or ambiguous, never a choice between two). Reading the
//! sidecars is tested IO; the check is made again under the write lock
//! ([`free`]) before a new run directory is renamed into place.
use super::SIDECAR;
use crate::write::atomic::conflict;
use crate::write::{Check, Op};
use std::path::Path;

/// The longest key, in characters.
pub const MAX: usize = 200;

/// A key as given: one line of 1 to [`MAX`] characters, no control character.
pub fn valid(key: &str) -> Result<&str, String> {
    let n = key.chars().count();
    if n == 0 || n > MAX || key.chars().any(char::is_control) {
        return Err(format!(
            "--key must be one line of 1 to {MAX} characters with no control character"
        ));
    }
    Ok(key)
}

/// The check, under the write lock, that no run holding `key` (open, or
/// closed with unseen records, #1776) exists: the one `checkpoint --new-run
/// --key` made, repeated.
pub fn free(key: &str) -> Op {
    free_except(key, None)
}

/// Like [`free`], excluding one run ID (used when reopening that run itself).
pub fn free_except(key: &str, except: Option<&str>) -> Op {
    let key = key.to_owned();
    let except = except.map(str::to_owned);
    Op::Check(Check::new(move |root| {
        let found = carrying(root, &key);
        let held: Vec<String> = open(&found)
            .into_iter()
            .filter(|id| except.as_deref() != Some(id.as_str()))
            .collect();
        if writfold_core::runs::keyed(held.len()) != writfold_core::runs::Keyed::New {
            return Err(conflict(format!(
                "run {} is already open for key {key}",
                held.join(", ")
            )));
        }
        Ok(())
    }))
}

/// The runs whose sidecar carries `key`: `(id, state)`, sorted by id.
/// Uses the write-once state fold (#1776): a run closed with unseen records
/// keeps its key (`"closed-unseen"`), so `open()` retains it.
pub fn carrying(root: &Path, key: &str) -> Vec<(String, String)> {
    let Ok(dirs) = super::list_dirs(root) else {
        return Vec::new();
    };
    let mut found: Vec<(String, String)> = dirs
        .into_iter()
        .filter_map(|(id, rel)| {
            let text = crate::files::text(root.join(&rel).join(SIDECAR)).ok()?;
            let value: serde_json::Value = serde_json::from_str(&text).ok()?;
            (value.get("key")?.as_str()? == key).then(|| {
                let legacy = value.get("state").and_then(|s| s.as_str());
                let folded = super::state::fold_dir(root, &rel, legacy);
                let word = if folded.frees_key {
                    "closed"
                } else if matches!(
                    folded.state,
                    writfold_core::runs::fold::FoldState::ClosedUnseen(_)
                ) {
                    "closed-unseen"
                } else {
                    "open"
                };
                (id, word.to_owned())
            })
        })
        .collect();
    found.sort();
    found
}

/// The runs holding the key (open, or closed with unseen records, #1776).
pub fn open(found: &[(String, String)]) -> Vec<String> {
    found
        .iter()
        .filter(|(_, state)| state != "closed")
        .map(|(id, _)| id.clone())
        .collect()
}
