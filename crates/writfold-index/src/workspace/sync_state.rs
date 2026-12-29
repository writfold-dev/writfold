//! Local sync status persisted at `<git dir>/writfold/sync.json` (#1778).
//!
//! Pure file read/write with zero Git starts so every verb trailer, `brief`,
//! and `resume` can surface stopped/failed sync state and remote held branches
//! without adding process overhead.
use crate::error::Result;
use crate::workspace::Workspace;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
use writfold_runtime::fs::{Keep, replace};

pub const FILE: &str = "sync.json";
pub const CLONE_ID_FILE: &str = "clone-id";

/// A held branch on the remote (`writfold-held/<id>`) that holds commits not
/// yet on the main branch.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HeldBranch {
    pub branch: String,
    pub commits: usize,
    pub runs: Vec<String>,
}

/// Persisted outcome of the most recent `kb sync` on this clone.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SyncState {
    pub status: String,
    pub detail: Option<String>,
    pub since: i64,
    pub tries: u32,
    pub unpushed: usize,
    pub held_branch: Option<String>,
    pub held_status: Option<String>,
    pub remote_held: Vec<HeldBranch>,
    pub last_remote_tip: Option<String>,
    pub updated: i64,
}

impl SyncState {
    pub fn is_ok(&self) -> bool {
        self.status == "ok"
    }

    pub fn load_from(state_dir: &Path) -> Option<Self> {
        let text = crate::files::text(state_dir.join(FILE)).ok()?;
        let v: Value = serde_json::from_str(&text).ok()?;
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        let remote_held = v
            .get("remote_held")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        let branch = item.get("branch")?.as_str()?.to_owned();
                        let commits = usize::try_from(item.get("commits")?.as_u64()?).ok()?;
                        let runs = item
                            .get("runs")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|r| r.as_str().map(str::to_owned))
                                    .collect()
                            })
                            .unwrap_or_default();
                        Some(HeldBranch {
                            branch,
                            commits,
                            runs,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            status: s("status")?,
            detail: s("detail"),
            since: v.get("since").and_then(Value::as_i64).unwrap_or(0),
            tries: v
                .get("tries")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0),
            unpushed: v
                .get("unpushed")
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(0),
            held_branch: s("held_branch"),
            held_status: s("held_status"),
            remote_held,
            last_remote_tip: s("last_remote_tip"),
            updated: v.get("updated").and_then(Value::as_i64).unwrap_or(0),
        })
    }

    pub fn load(ws: &Workspace) -> Option<Self> {
        let state_dir = ws.repo.as_ref()?.git_dir.join("writfold");
        Self::load_from(&state_dir)
    }

    pub fn save(&self, state_dir: &Path) -> Result<()> {
        std::fs::create_dir_all(state_dir)?;
        let held: Vec<Value> = self
            .remote_held
            .iter()
            .map(|h| json!({"branch": h.branch, "commits": h.commits, "runs": h.runs}))
            .collect();
        let value = json!({
            "status": self.status,
            "detail": self.detail,
            "since": self.since,
            "tries": self.tries,
            "unpushed": self.unpushed,
            "held_branch": self.held_branch,
            "held_status": self.held_status,
            "remote_held": held,
            "last_remote_tip": self.last_remote_tip,
            "updated": self.updated,
        });
        let bytes = serde_json::to_vec_pretty(&value)
            .map_err(|e| crate::error::KbError::Usage(format!("sync state: {e}")))?;
        replace(&state_dir.join(FILE), &bytes, Keep::Durable)?;
        Ok(())
    }
}

/// Persistent 8-hex clone identifier under `<git dir>/writfold/clone-id`.
pub fn clone_id(state_dir: &Path) -> Result<String> {
    let path = state_dir.join(CLONE_ID_FILE);
    if let Ok(existing) = crate::files::text(&path) {
        let trimmed = existing.trim();
        if !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(trimmed.to_owned());
        }
    }
    std::fs::create_dir_all(state_dir)?;
    let mut hash = Sha256::new();
    hash.update(state_dir.to_string_lossy().as_bytes());
    hash.update(std::process::id().to_le_bytes());
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    hash.update(nanos.to_le_bytes());
    let full = writfold_records::hex::hex(&hash.finalize());
    let id = full.get(..8).unwrap_or(&full).to_owned();
    replace(&path, format!("{id}\n").as_bytes(), Keep::Durable)?;
    Ok(id)
}

/// Format an elapsed duration concisely (`40s`, `12m`, `3h`, `2d`).
pub fn format_age(seconds: i64) -> String {
    let s = seconds.max(0);
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m", s / 60)
    } else if s < 86_400 {
        format!("{}h", s / 3600)
    } else {
        format!("{}d", s / 86_400)
    }
}

/// Trailer words for any verb when `<git dir>/writfold/sync.json` holds a
/// non-ok state (#1778). Returns empty when no `sync.json` exists or status is ok.
pub fn trailer_words(ws: &Workspace, now: i64) -> Vec<(&'static str, String)> {
    let Some(state) = SyncState::load(ws) else {
        return Vec::new();
    };
    if state.is_ok() {
        return Vec::new();
    }
    let mut words = vec![("sync", state.status.clone())];
    if state.since > 0 && now >= state.since {
        words.push(("since", format_age(now - state.since)));
    }
    if state.tries > 0 {
        words.push(("tries", state.tries.to_string()));
    }
    if state.unpushed > 0 {
        words.push(("unpushed", state.unpushed.to_string()));
    }
    if let Some(branch) = &state.held_branch {
        words.push(("held", branch.clone()));
    } else if state.held_status.as_deref() == Some("failed") {
        words.push(("held", "failed".into()));
    }
    words
}

/// Notes for `brief` summarizing non-ok sync status and any remote held branches.
pub fn brief_notes(ws: &Workspace) -> Vec<String> {
    let Some(state) = SyncState::load(ws) else {
        return Vec::new();
    };
    let mut notes = Vec::new();
    if !state.is_ok() {
        let detail = state
            .detail
            .as_deref()
            .map(|d| format!(" {d}"))
            .unwrap_or_default();
        notes.push(format!(
            "sync={}{detail}; next: writfold kb sync",
            state.status
        ));
    }
    for held in &state.remote_held {
        if held.commits == 0 {
            continue;
        }
        let runs = if held.runs.is_empty() {
            String::new()
        } else {
            format!(" (runs: {})", held.runs.join(", "))
        };
        notes.push(format!(
            "held branch {} has {} unmerged commit(s){runs}",
            held.branch, held.commits
        ));
    }
    notes
}

/// Notes for `resume` naming any remote held branches that touch `run_id`.
pub fn resume_notes(ws: &Workspace, run_id: &str) -> Vec<String> {
    let Some(state) = SyncState::load(ws) else {
        return Vec::new();
    };
    let mut notes = Vec::new();
    for held in &state.remote_held {
        if held.commits > 0 && held.runs.iter().any(|r| r == run_id) {
            notes.push(format!(
                "held branch {} holds {} unmerged commit(s) touching run {run_id}",
                held.branch, held.commits
            ));
        }
    }
    notes
}
