//! Local sync status persisted at `<git dir>/writfold/sync.json` (#1778, #1779).
//!
//! Pure file read/write with zero Git starts so every verb trailer, `brief`,
//! `resume`, hooks, and the harness status line can surface sync state without
//! adding process overhead.
use crate::error::Result;
use crate::workspace::Workspace;
use crate::workspace::sync_config::{FastOwed, fast_owed};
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
    pub oldest_unpushed: i64,
    pub held_branch: Option<String>,
    pub held_status: Option<String>,
    pub remote_held: Vec<HeldBranch>,
    pub last_remote_tip: Option<String>,
    pub updated: i64,
    /// True after a hook `systemMessage` has notified the operator of failure;
    /// cleared once recovery has been announced (#1779).
    pub hook_notified_failed: bool,
    /// True when sync recovered after a failure that was announced via hook
    /// `systemMessage`, so the next hook announces recovery once (#1779).
    pub hook_notify_recovered: bool,
    /// Number of Writfold commits made on a branch not named in `[push] allow`.
    pub wrong_branch_commits: usize,
    pub wrong_branch_name: Option<String>,
}

impl SyncState {
    pub fn is_ok(&self) -> bool {
        self.status == "ok"
    }

    pub fn load_from(state_dir: &Path) -> Option<Self> {
        let text = crate::files::text(state_dir.join(FILE)).ok()?;
        let v: Value = serde_json::from_str(&text).ok()?;
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        let u = |k: &str| {
            v.get(k)
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(0)
        };
        let remote_held = parse_held(v.get("remote_held"));
        Some(Self {
            status: s("status")?,
            detail: s("detail"),
            since: v.get("since").and_then(Value::as_i64).unwrap_or(0),
            tries: v
                .get("tries")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0),
            unpushed: u("unpushed"),
            oldest_unpushed: v
                .get("oldest_unpushed")
                .and_then(Value::as_i64)
                .unwrap_or(0),
            held_branch: s("held_branch"),
            held_status: s("held_status"),
            remote_held,
            last_remote_tip: s("last_remote_tip"),
            updated: v.get("updated").and_then(Value::as_i64).unwrap_or(0),
            hook_notified_failed: v
                .get("hook_notified_failed")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            hook_notify_recovered: v
                .get("hook_notify_recovered")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            wrong_branch_commits: u("wrong_branch_commits"),
            wrong_branch_name: s("wrong_branch_name"),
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
            "oldest_unpushed": self.oldest_unpushed,
            "held_branch": self.held_branch,
            "held_status": self.held_status,
            "remote_held": held,
            "last_remote_tip": self.last_remote_tip,
            "updated": self.updated,
            "hook_notified_failed": self.hook_notified_failed,
            "hook_notify_recovered": self.hook_notify_recovered,
            "wrong_branch_commits": self.wrong_branch_commits,
            "wrong_branch_name": self.wrong_branch_name,
        });
        let bytes = serde_json::to_vec_pretty(&value)
            .map_err(|e| crate::error::KbError::Usage(format!("sync state: {e}")))?;
        replace(&state_dir.join(FILE), &bytes, Keep::Durable)?;
        Ok(())
    }
}

fn parse_held(val: Option<&Value>) -> Vec<HeldBranch> {
    val.and_then(Value::as_array)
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
        .unwrap_or_default()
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

/// Trailer words for any verb (#1778, #1779): non-ok `sync.json`, `sync=off`
/// when `push = "after-write"` lacks consent, or `sync=owed:N`.
pub fn trailer_words(ws: &Workspace, now: i64) -> Vec<(&'static str, String)> {
    let state = SyncState::load(ws);
    if let Some(st) = state.as_ref().filter(|s| !s.is_ok()) {
        let mut words = vec![("sync", st.status.clone())];
        if st.since > 0 && now >= st.since {
            words.push(("since", format_age(now - st.since)));
        }
        if st.tries > 0 {
            words.push(("tries", st.tries.to_string()));
        }
        if st.unpushed > 0 {
            words.push(("unpushed", st.unpushed.to_string()));
        }
        if let Some(branch) = &st.held_branch {
            words.push(("held", branch.clone()));
        } else if st.held_status.as_deref() == Some("failed") {
            words.push(("held", "failed".into()));
        }
        return words;
    }
    match fast_owed(ws) {
        FastOwed::Off { .. } => vec![("sync", "off".into())],
        FastOwed::Allowed {
            head_differs: true, ..
        } => {
            let count = state.as_ref().map_or(1, |s| s.unpushed.max(1));
            let mut words = vec![("sync", format!("owed:{count}"))];
            if let Some(oldest) = state
                .as_ref()
                .map(|s| s.oldest_unpushed)
                .filter(|&t| t > 0 && now >= t)
            {
                words.push(("oldest", format_age(now - oldest)));
            }
            words
        }
        _ => Vec::new(),
    }
}

/// Extra trailer/answer notes for `sync=off` and wrong-branch commits (#1779).
pub fn trailer_notes(ws: &Workspace) -> Vec<String> {
    let state = SyncState::load(ws);
    let mut notes = Vec::new();
    match fast_owed(ws) {
        FastOwed::Off { .. } => {
            notes.push(
                "sync=off: this KB asks for a push after each write; allow it with writfold kb sync --allow-push"
                    .into(),
            );
        }
        FastOwed::WrongBranch {
            branch,
            head_differs,
            ..
        } => {
            let n = state
                .as_ref()
                .filter(|s| s.wrong_branch_name.as_deref() == Some(&branch))
                .map_or(0, |s| s.wrong_branch_commits);
            let n = if n > 0 { n } else { usize::from(head_differs) };
            if n > 0 {
                notes.push(format!("{n} commits of Writfold on {branch} are not sent"));
            }
        }
        _ => {}
    }
    notes
}

/// Record that this verb made `count` new KB commit(s), updating lightweight
/// local hints (`unpushed`, `oldest_unpushed`, `wrong_branch_commits`) with
/// zero Git spawns (#1779).
pub fn note_commits(ws: &Workspace, count: usize, now: i64) {
    if count == 0 {
        return;
    }
    let Some(repo) = &ws.repo else {
        return;
    };
    let state_dir = repo.git_dir.join("writfold");
    match fast_owed(ws) {
        FastOwed::WrongBranch { branch, .. } => {
            let mut st = SyncState::load_from(&state_dir).unwrap_or_else(|| SyncState {
                status: "ok".into(),
                ..SyncState::default()
            });
            if st.wrong_branch_name.as_deref() == Some(&branch) {
                st.wrong_branch_commits = st.wrong_branch_commits.saturating_add(count);
            } else {
                st.wrong_branch_name = Some(branch);
                st.wrong_branch_commits = count;
            }
            st.updated = now;
            #[expect(
                clippy::let_underscore_must_use,
                reason = "local sync hint update is best-effort"
            )]
            let _ = st.save(&state_dir);
        }
        FastOwed::Allowed {
            head_differs: true, ..
        } => {
            let mut st = SyncState::load_from(&state_dir).unwrap_or_else(|| SyncState {
                status: "ok".into(),
                ..SyncState::default()
            });
            if st.is_ok() {
                st.unpushed = st.unpushed.saturating_add(count);
                if st.oldest_unpushed == 0 {
                    st.oldest_unpushed = now;
                }
                st.updated = now;
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "local sync hint update is best-effort"
                )]
                let _ = st.save(&state_dir);
            }
        }
        _ => {}
    }
}

/// Concise status string for the interactive harness status line (#1779),
/// e.g. `"kb: 9 not pushed, remote unreachable 12m"`.
pub fn harness_status_line(ws: &Workspace, now: i64) -> Option<String> {
    let state = SyncState::load(ws);
    if let Some(st) = state.as_ref().filter(|s| !s.is_ok()) {
        let age = if st.since > 0 && now >= st.since {
            format!(" {}", format_age(now - st.since))
        } else {
            String::new()
        };
        let why = match st.status.as_str() {
            "failed:timeout" | "failed:network" => format!("remote unreachable{age}"),
            other => other.to_owned(),
        };
        return Some(if st.unpushed > 0 {
            format!("kb: {} not pushed, {why}", st.unpushed)
        } else {
            format!("kb: {why}")
        });
    }
    match fast_owed(ws) {
        FastOwed::Off { .. } => Some("kb: sync=off (allow with kb sync --allow-push)".into()),
        FastOwed::Allowed {
            head_differs: true, ..
        } => {
            let n = state.as_ref().map_or(1, |s| s.unpushed.max(1));
            Some(format!("kb: {n} not pushed"))
        }
        _ => None,
    }
}

/// Notes for `brief` summarizing non-ok sync status, owed/off state, and held branches.
pub fn brief_notes(ws: &Workspace) -> Vec<String> {
    let mut notes = trailer_notes(ws);
    let Some(state) = SyncState::load(ws) else {
        return notes;
    };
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
