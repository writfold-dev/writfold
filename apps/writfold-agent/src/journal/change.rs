//! Multi-file change journal lines and startup recovery (#1736).
//!
//! A change naming more than one file writes `change_open` (synced) before
//! its first write and `change_closed` after its last. The open line holds
//! each cell's digest before and after and no file bytes. At the next start
//! any open change is inspected read-only via the proved
//! `native::change::stands`, reported without writing any file, and files
//! found holding the new text receive the view the call would have given.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use writfold_core::native::change::{Found, Stands, stands};
use writfold_harness::id::{AgentId, CallId};

/// One cell found holding the new text during startup recovery: the caller
/// records this view in memory (no disk write).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveredCell {
    pub agent: AgentId,
    pub canonical: PathBuf,
    pub digest: Option<Vec<u8>>,
    pub whole: bool,
}

/// One cell recorded in a `change_open` journal line (digests only, no bytes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellDigest {
    pub path: String,
    pub canonical: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub whole: bool,
}

/// An open multi-file change written to the journal before its first write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenChange {
    pub call: CallId,
    pub agent: AgentId,
    pub cells: Vec<CellDigest>,
}

pub fn encode_open(open: &OpenChange) -> Value {
    let cells: Vec<Value> = open
        .cells
        .iter()
        .map(|cell| {
            json!({
                "path": cell.path,
                "canonical": cell.canonical,
                "before": cell.before,
                "after": cell.after,
                "whole": cell.whole,
            })
        })
        .collect();
    json!({
        "change_open": {
            "call": open.call.0,
            "agent": open.agent.0,
            "cells": cells,
        }
    })
}

pub fn encode_closed(call: CallId) -> Value {
    json!({ "change_closed": { "call": call.0 } })
}

pub fn decode_open(value: &Value) -> Result<OpenChange, String> {
    let call = CallId(super::decode::number(value, "call")?);
    let agent = super::decode::agent(value, "agent")?;
    let list = value["cells"]
        .as_array()
        .ok_or("change_open: missing cells")?;
    let mut cells = Vec::with_capacity(list.len());
    for item in list {
        cells.push(CellDigest {
            path: super::decode::text(item, "path")?,
            canonical: super::decode::text(item, "canonical")?,
            before: super::decode::optional(item, "before"),
            after: super::decode::optional(item, "after"),
            whole: item["whole"].as_bool().unwrap_or(false),
        });
    }
    Ok(OpenChange { call, agent, cells })
}

pub fn decode_closed(value: &Value) -> Result<CallId, String> {
    Ok(CallId(super::decode::number(value, "call")?))
}

/// Every `change_open` in `rows` with no subsequent `change_closed`.
pub fn open_changes(rows: &[super::Line]) -> Vec<OpenChange> {
    let closed: BTreeSet<CallId> = rows
        .iter()
        .filter_map(|row| match row {
            super::Line::ChangeClosed { call } => Some(*call),
            _ => None,
        })
        .collect();
    rows.iter()
        .filter_map(|row| match row {
            super::Line::ChangeOpen(open) if !closed.contains(&open.call) => Some(open.clone()),
            _ => None,
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let pair = std::str::from_utf8(bytes.get(i..i + 2)?).ok()?;
        out.push(u8::from_str_radix(pair, 16).ok()?);
        i += 2;
    }
    Some(out)
}

fn inspect(cell: &CellDigest) -> Found {
    let path = Path::new(&cell.canonical);
    let present = match std::fs::read(path) {
        Ok(bytes) => Some(hex(&Sha256::digest(&bytes))),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Found::Other,
    };
    if present == cell.after {
        Found::New
    } else if present == cell.before {
        Found::Old
    } else {
        Found::Other
    }
}

/// Inspect an open change read-only, classify it with the proved
/// `native::change::stands`, and return the startup notice plus the cells
/// found holding the new text so the caller can grant their views in
/// memory. Writes nothing to any file.
pub fn recover(open: &OpenChange) -> (String, Vec<RecoveredCell>) {
    let mut found = Vec::with_capacity(open.cells.len());
    let mut hold_new = Vec::new();
    let mut as_before = Vec::new();
    let mut moved = Vec::new();
    let mut recovered = Vec::new();
    for cell in &open.cells {
        let state = inspect(cell);
        found.push(state);
        match state {
            Found::New => {
                hold_new.push(cell.path.as_str());
                recovered.push(RecoveredCell {
                    agent: open.agent,
                    canonical: PathBuf::from(&cell.canonical),
                    digest: cell.after.as_deref().and_then(unhex),
                    whole: cell.whole,
                });
            }
            Found::Old => as_before.push(cell.path.as_str()),
            Found::Other => moved.push(cell.path.as_str()),
        }
    }
    let summary = match stands(&found) {
        Stands::All => format!("  hold the new text: {}", hold_new.join(", ")),
        Stands::None => {
            let mut parts = Vec::new();
            if !as_before.is_empty() {
                parts.push(format!("as before: {}", as_before.join(", ")));
            }
            if !moved.is_empty() {
                parts.push(format!("other bytes: {}", moved.join(", ")));
            }
            format!("  {}", parts.join("      "))
        }
        Stands::Some { .. } => {
            let mut parts = vec![format!("hold the new text: {}", hold_new.join(", "))];
            if !as_before.is_empty() {
                parts.push(format!("as before: {}", as_before.join(", ")));
            }
            if !moved.is_empty() {
                parts.push(format!("other bytes: {}", moved.join(", ")));
            }
            format!("  {}", parts.join("      "))
        }
    };
    let count = open.cells.len();
    let text = format!(
        "a change of {count} files was cut off when this session stopped\n{summary}\nnothing was finished: ask for the rest if it is still wanted"
    );
    (text, recovered)
}
