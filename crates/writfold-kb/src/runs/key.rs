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

/// The check, under the write lock, that no open run carries `key`: the one
/// `checkpoint --new-run --key` made, repeated.
pub fn free(key: &str) -> Op {
    let key = key.to_owned();
    Op::Check(Check::new(move |root| {
        let found = carrying(root, &key);
        let open = open(&found);
        if writfold_core::runs::keyed(open.len()) != writfold_core::runs::Keyed::New {
            return Err(conflict(format!(
                "run {} is already open for key {key}",
                open.join(", ")
            )));
        }
        Ok(())
    }))
}

/// The runs whose sidecar carries `key`: `(id, state)`, sorted by id.
pub fn carrying(root: &Path, key: &str) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(root.join("runs")) else {
        return Vec::new();
    };
    let mut found: Vec<(String, String)> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            let text = crate::files::text(e.path().join(SIDECAR)).ok()?;
            let value: serde_json::Value = serde_json::from_str(&text).ok()?;
            (value.get("key")?.as_str()? == key).then(|| {
                let state = value
                    .get("state")
                    .and_then(|s| s.as_str())
                    .unwrap_or("open");
                (id, state.to_owned())
            })
        })
        .collect();
    found.sort();
    found
}

/// The open runs among those carrying the key.
pub fn open(found: &[(String, String)]) -> Vec<String> {
    found
        .iter()
        .filter(|(_, state)| state == "open")
        .map(|(id, _)| id.clone())
        .collect()
}
