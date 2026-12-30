//! Idempotent external appends to a session journal (#1406): every external
//! line carries a sender-chosen `id`. Sending the same `id` twice records it
//! once and answers `"already recorded"` without appending a duplicate.
use super::time;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io::{Read as _, Write as _};
use std::path::Path;
use writfold_harness::{bus::Sender, event::Event};

/// Result of an idempotent external append (#1406).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppendOutcome {
    Recorded,
    AlreadyRecorded,
}

impl std::fmt::Display for AppendOutcome {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppendOutcome::Recorded => out.write_str("recorded"),
            AppendOutcome::AlreadyRecorded => out.write_str("already recorded"),
        }
    }
}

/// One external line written to the journal under a sender `id`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct External {
    pub id: String,
    pub payload: Value,
}

pub fn encode(ext: &External) -> Value {
    json!({"external": {"id": ext.id, "payload": ext.payload}})
}

pub fn decode(value: &Value) -> Result<External, String> {
    let id = value["id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("external line without id")?
        .to_owned();
    let payload = value
        .get("payload")
        .cloned()
        .ok_or("external line without payload")?;
    Ok(External { id, payload })
}

/// Collect all external sender IDs already present in decoded journal lines.
pub fn known_ids(rows: &[super::Line]) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for row in rows {
        match row {
            super::Line::External(ext) => {
                ids.insert(ext.id.clone());
            }
            super::Line::Applied(Event::OperatorMail {
                from: Sender::Program,
                id: Some(id),
                ..
            }) => {
                ids.insert(id.clone());
            }
            super::Line::Fate(fate) => {
                ids.insert(fate.id.clone());
            }
            _ => {}
        }
    }
    ids
}

/// Extract sender `id` from a raw JSON journal line if it represents an
/// external line, program mail, or mail fate.
pub(super) fn raw_external_id(value: &Value) -> Option<&str> {
    if let Some(id) = value.get("external").and_then(|e| e["id"].as_str()) {
        return Some(id);
    }
    if let Some(id) = value.get("fate").and_then(|f| f["id"].as_str()) {
        return Some(id);
    }
    value
        .get("applied")
        .and_then(|a| a.get("operator_mail"))
        .and_then(|m| m["id"].as_str())
}

/// Idempotently append an external line carrying sender `id` to `at`.
/// Takes a brief exclusive lock so concurrent external appenders see each
/// other's IDs and consecutive `seq` numbers.
pub fn append_idempotent(at: &Path, id: &str, payload: Value) -> Result<AppendOutcome, String> {
    if id.trim().is_empty() {
        return Err("external append requires a non-empty id".to_owned());
    }
    if let Some(dir) = at.parent() {
        std::fs::create_dir_all(dir).map_err(|why| format!("{}: {why}", dir.display()))?;
    }
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(at)
        .map_err(|why| format!("{}: {why}", at.display()))?;
    if !super::log::lock(&file).map_err(|why| format!("{}: {why}", at.display()))? {
        return Err("journal is held by another process".to_owned());
    }
    let mut locked = super::log::Locked(file);
    let mut bytes = Vec::new();
    locked
        .0
        .read_to_end(&mut bytes)
        .map_err(|why| format!("{}: {why}", at.display()))?;
    let mut last_seq = 0u64;
    for raw in bytes.split(|b| *b == b'\n') {
        if raw.is_empty() {
            continue;
        }
        if let Ok(val) = serde_json::from_slice::<Value>(raw) {
            if let Some(seq) = val.get("seq").and_then(Value::as_u64) {
                last_seq = last_seq.max(seq);
            }
            if raw_external_id(&val) == Some(id) {
                return Ok(AppendOutcome::AlreadyRecorded);
            }
        }
    }
    let mut line = encode(&External {
        id: id.to_owned(),
        payload,
    });
    if let Value::Object(map) = &mut line {
        map.insert("at".to_owned(), json!(time::format_utc(time::now_secs())));
        map.insert("seq".to_owned(), json!(last_seq.saturating_add(1)));
    }
    let mut out = line.to_string().into_bytes();
    out.push(b'\n');
    locked
        .0
        .write_all(&out)
        .and_then(|()| locked.0.sync_data())
        .map_err(|why| format!("{}: {why}", at.display()))?;
    Ok(AppendOutcome::Recorded)
}
