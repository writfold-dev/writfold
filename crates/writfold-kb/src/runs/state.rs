//! Write-once run state changes and their union fold (#1776, RFC
//! 2026-12-26-many-writers-one-kb).
//!
//! Each `status RUN --set open|closed` writes one create-new file under
//! `runs/<run>/state/<UTC>-<6hex>.json` (`schema = "writfold-run-state/1"`)
//! carrying `saw`: every run-relative file path its writer saw under
//! `runs/<run>/` (earlier state changes among them). The effective state is
//! decided by the proved kernels in [`writfold_core::runs::fold`]:
//! - `state_of`: heads (changes no other change saw) decide; any opening head
//!   opens the run; all closing heads close it, cleanly only when every
//!   deciding close saw every run record, else `ClosedUnseen(n)`.
//! - `frees_key`: only a clean `Closed` frees the run's key.
//! - `close_incomplete`: `incomplete` dominates `complete` across concurrent
//!   deciding closes.
use crate::error::Result;
use crate::index::query::Rec;
use crate::runs::SIDECAR;
use crate::session::Session;
use crate::time;
use crate::write::Op;
use crate::write::json::{Json, object};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;
use writfold_core::runs::fold::{
    FoldState, StateChange, close_incomplete, frees_key, is_change_head, state_of,
};

pub const SCHEMA: &str = "writfold-run-state/1";
pub const DIR: &str = "state";

/// One parsed state-change file under `runs/<run>/state/`.
#[derive(Clone, Debug)]
pub struct ChangeRecord {
    pub path: String,
    pub rel: String,
    pub to: String,
    pub recorded: String,
    pub note: Option<String>,
    pub by: Option<String>,
    pub complete: bool,
    pub over: Vec<String>,
    pub saw: Vec<String>,
}

/// Summary of a deciding reopen from `state/*.json`.
#[derive(Clone, Debug)]
pub struct ReopenRecord {
    pub path: String,
    pub at: String,
    pub note: String,
    pub by: Option<String>,
    pub was_closed: Option<String>,
}

/// Result of folding `runs/<run>/state/*.json` (with legacy sidecar fallback).
#[derive(Clone)]
pub struct Folded {
    pub has_changes: bool,
    pub state: FoldState,
    pub frees_key: bool,
    pub incomplete: bool,
    pub unseen: Vec<String>,
    pub reopened: Option<ReopenRecord>,
    pub latest_close: Option<(String, Option<String>)>,
}

impl Folded {
    /// Effective state word (`"open"` or `"closed"`).
    pub fn word(&self) -> &'static str {
        match self.state {
            FoldState::Open => "open",
            FoldState::Closed | FoldState::ClosedUnseen(_) => "closed",
        }
    }
}

/// Target of a new write-once state-change file.
pub enum ChangeTo<'a> {
    Closed {
        note: Option<&'a str>,
        over: Option<&'a [String]>,
    },
    Open {
        note: &'a str,
        by: Option<&'a str>,
    },
}

/// Collect all non-dot run-relative file paths under `root/run_dir`, plus
/// per-section keys (`checkpoint.md#1`, ...) when legacy `checkpoint.md`
/// exists, for `saw`-based step windows (#1775).
pub fn saw_entries(root: &Path, run_dir: &str) -> Vec<String> {
    let mut out = list_run_files(root, run_dir, true);
    let legacy = root.join(run_dir).join("checkpoint.md");
    if let Ok(text) = crate::files::text(legacy) {
        for idx in 1..=crate::parse::sections(&text).len() {
            out.push(format!("checkpoint.md#{idx}"));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Collect all non-dot run-relative file paths under `root/run_dir`.
/// When `include_state` is false, `state/*.json` files are excluded (they are
/// state changes, not work records that a concurrent close must have seen).
pub fn list_run_files(root: &Path, run_dir: &str, include_state: bool) -> Vec<String> {
    let mut out = Vec::new();
    let base = root.join(run_dir);
    walk_files(&base, "", include_state, &mut out);
    out.sort();
    out
}

fn walk_files(dir: &Path, rel: &str, include_state: bool, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let next = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            if !include_state && next == DIR {
                continue;
            }
            walk_files(&entry.path(), &next, include_state, out);
        } else if ft.is_file() {
            out.push(next);
        }
    }
}

fn parse_change(path: String, rel: String, text: &str) -> Option<ChangeRecord> {
    let value: Value = serde_json::from_str(text).ok()?;
    let map = value.as_object()?;
    if map.get("schema").and_then(Value::as_str) != Some(SCHEMA) {
        return None;
    }
    let to = map.get("to").and_then(Value::as_str)?.to_owned();
    if !matches!(to.as_str(), "open" | "closed") {
        return None;
    }
    let recorded = map
        .get("recorded")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let note = map.get("note").and_then(Value::as_str).map(str::to_owned);
    let by = map.get("by").and_then(Value::as_str).map(str::to_owned);
    let complete = map.get("complete").and_then(Value::as_str) != Some("incomplete");
    let over = map
        .get("over")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let saw = map
        .get("saw")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    Some(ChangeRecord {
        path,
        rel,
        to,
        recorded,
        note,
        by,
        complete,
        over,
        saw,
    })
}

/// Read all valid state-change files under `runs/<run>/state/`.
pub fn read_changes(root: &Path, run_dir: &str) -> Vec<ChangeRecord> {
    let dir = root.join(run_dir).join(DIR);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let is_file = e.file_type().is_ok_and(|t| t.is_file());
            (is_file && !name.starts_with('.') && name.ends_with(".json")).then_some(name)
        })
        .collect();
    names.sort();
    let mut out = Vec::new();
    for name in names {
        let rel = format!("{DIR}/{name}");
        let path = format!("{run_dir}/{rel}");
        if let Ok(text) = crate::files::text(dir.join(&name))
            && let Some(rec) = parse_change(path, rel, &text)
        {
            out.push(rec);
        }
    }
    out
}

/// Fold the run's write-once state changes (plus optional legacy sidecar state).
pub fn fold_dir(root: &Path, run_dir: &str, legacy_sidecar_state: Option<&str>) -> Folded {
    let mut changes = read_changes(root, run_dir);
    if changes.is_empty() {
        let state = match legacy_sidecar_state {
            Some("closed") => FoldState::Closed,
            _ => FoldState::Open,
        };
        return Folded {
            has_changes: false,
            state,
            frees_key: frees_key(state),
            incomplete: false,
            unseen: Vec::new(),
            reopened: None,
            latest_close: None,
        };
    }
    if let Some(word @ ("open" | "closed")) = legacy_sidecar_state {
        let anchor = if root.join(run_dir).join(SIDECAR).is_file() {
            SIDECAR
        } else {
            "manifest.json"
        };
        changes.insert(
            0,
            ChangeRecord {
                path: format!("{run_dir}/{anchor}"),
                rel: anchor.to_owned(),
                to: word.to_owned(),
                recorded: String::new(),
                note: None,
                by: None,
                complete: true,
                over: Vec::new(),
                saw: Vec::new(),
            },
        );
    }
    let records = list_run_files(root, run_dir, false);
    fold_changes(&changes, records)
}

fn fold_changes(changes: &[ChangeRecord], records: Vec<String>) -> Folded {
    let mut ids: BTreeMap<String, u32> = BTreeMap::new();
    let mut intern = |s: &str| -> u32 {
        if let Some(&id) = ids.get(s) {
            return id;
        }
        let next = u32::try_from(ids.len() + 1).unwrap_or(u32::MAX);
        ids.insert(s.to_owned(), next);
        next
    };
    for c in changes {
        intern(&c.rel);
        for s in &c.saw {
            intern(s);
        }
    }
    let record_pairs: Vec<(String, u32)> = records
        .into_iter()
        .map(|r| {
            let id = intern(&r);
            (r, id)
        })
        .collect();
    let core_changes: Vec<StateChange> = changes
        .iter()
        .map(|c| StateChange {
            id: ids.get(&c.rel).copied().unwrap_or(0),
            closes: c.to == "closed",
            incomplete: !c.complete,
            saw: c.saw.iter().filter_map(|s| ids.get(s).copied()).collect(),
        })
        .collect();
    let record_ids: Vec<u32> = record_pairs.iter().map(|(_, id)| *id).collect();
    let state = state_of(&core_changes, &record_ids);
    let incomplete = close_incomplete(&core_changes);
    let heads: Vec<usize> = (0..core_changes.len())
        .filter(|&i| is_change_head(&core_changes, i))
        .collect();
    let unseen = match state {
        FoldState::ClosedUnseen(_) => record_pairs
            .iter()
            .filter(|(_, rid)| {
                heads
                    .iter()
                    .any(|&h| core_changes[h].closes && !core_changes[h].saw.contains(rid))
            })
            .map(|(path, _)| path.clone())
            .collect(),
        _ => Vec::new(),
    };
    let latest_close = changes
        .iter()
        .rev()
        .find(|c| c.to == "closed" && !c.recorded.is_empty())
        .map(|c| (c.recorded.clone(), c.note.clone()));
    let reopened = heads.iter().rev().find_map(|&h| {
        let c = &changes[h];
        (c.to == "open" && !c.recorded.is_empty()).then(|| ReopenRecord {
            path: c.path.clone(),
            at: c.recorded.clone(),
            note: c.note.clone().unwrap_or_default(),
            by: c.by.clone(),
            was_closed: latest_close.as_ref().map(|(at, _)| at.clone()),
        })
    });
    Folded {
        has_changes: true,
        state,
        frees_key: frees_key(state),
        incomplete,
        unseen,
        reopened,
        latest_close,
    }
}

/// Attach `!unseen:<n>`, unseen record names, and `!incomplete` flags to a run row.
pub fn show_flags(folded: &Folded, row: &mut crate::emit::Row) {
    if let FoldState::ClosedUnseen(n) = folded.state {
        row.flags.push(format!("unseen:{n}"));
        if !folded.unseen.is_empty() {
            row.more.push(crate::emit::More {
                label: "unseen",
                text: folded.unseen.join(", "),
                ..crate::emit::More::default()
            });
        }
    }
    if folded.incomplete && !row.flags.iter().any(|f| f == "incomplete") {
        row.flags.push("incomplete".into());
    }
}

/// Build the create-new `Op::Create` for one write-once state-change file
/// under `runs/<run>/state/<UTC>-<6hex>.json`.
pub fn write_op(session: &Session<'_>, rec: &Rec, to: &ChangeTo<'_>) -> Result<Op> {
    let run_dir = crate::runs::dir(rec);
    let stamp = time::stamp(session.now);
    let author_line = crate::author::Stamp::for_workspace(session.ws).format_line();
    let saw = list_run_files(&session.ws.root, &run_dir, true);
    let mut fields: Vec<(&str, Json)> = vec![
        ("schema", Json::Text(SCHEMA.into())),
        ("run_id", Json::Text(rec.id.clone())),
        (
            "to",
            Json::Text(
                match to {
                    ChangeTo::Closed { .. } => "closed",
                    ChangeTo::Open { .. } => "open",
                }
                .into(),
            ),
        ),
        ("recorded", Json::Text(stamp.clone())),
        ("author", Json::Text(author_line)),
    ];
    match to {
        ChangeTo::Closed { note, over } => {
            if let Some(n) = note {
                fields.push(("note", Json::Text((*n).to_owned())));
            }
            let word = if over.is_some() {
                "incomplete"
            } else {
                "complete"
            };
            fields.push(("complete", Json::Text(word.into())));
            if let Some(items) = over
                && !items.is_empty()
            {
                fields.push(("over", Json::List(items.to_vec())));
            }
        }
        ChangeTo::Open { note, by } => {
            fields.push(("note", Json::Text((*note).to_owned())));
            if let Some(b) = by {
                fields.push(("by", Json::Text((*b).to_owned())));
            }
        }
    }
    fields.push(("saw", Json::List(saw)));
    let bytes = object(&fields).into_bytes();
    let compact: String = stamp.chars().filter(|c| *c != '-' && *c != ':').collect();
    let hex = &crate::hex::hex(&Sha256::digest(&bytes))[..6];
    let path = format!("{run_dir}/{DIR}/{compact}-{hex}.json");
    Ok(Op::Create { path, bytes })
}
