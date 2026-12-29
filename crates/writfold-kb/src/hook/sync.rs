//! Hook-side auto-sync trigger, failure/recovery `systemMessage`, and
//! model-free fact entries at stop, session-end, and pre-compact (#1779).
//!
//! Uses only `writfold_index::workspace::{sync_config, sync_state}` and
//! `writfold_runtime::process` (zero dependency on `crate::sync`, keeping
//! module boundaries acyclic).
use super::HookOutput;
use crate::draft;
use crate::time;
use crate::workspace::Workspace;
use crate::workspace::sync_config::{FastOwed, fast_owed};
use crate::workspace::sync_state::{SyncState, format_age};
use crate::write::Op;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Minimum seconds a sync failure must persist before notifying the user via
/// hook `systemMessage` (one minute, #1779).
const FAIL_NOTIFY_SECS: i64 = 60;

/// The repository facts of `cwd`, as a JSON object (empty outside one).
pub(super) fn place(cwd: &Path) -> Result<Value, String> {
    let tool = crate::workspace::GitTool::locate().map_err(|e| e.to_string())?;
    let git = tool.admit().map_err(|e| e.to_string())?;
    let mut map = Map::new();
    if let Some(found) = crate::write::run::observe_place(&git, cwd).map_err(|e| e.to_string())? {
        for (key, value) in found.fields {
            map.insert(
                if key == "base" { "head" } else { key }.into(),
                value.into(),
            );
        }
        map.insert("dirty".into(), found.dirty.into());
    }
    Ok(Value::Object(map))
}

pub(super) fn check_draft_secret(
    ws: &Workspace,
    session: &str,
    d: &Map<String, Value>,
) -> Result<(), String> {
    if crate::write::commit::setting(ws) != crate::write::commit::Setting::EachWrite {
        return Ok(());
    }
    let rendered = serde_json::to_string_pretty(d).unwrap_or_default();
    let machine = crate::write::commit::secret::machine_secrets();
    if let Some(hit) = crate::write::commit::secret::check_text(
        &format!("drafts/{session}.json"),
        &rendered,
        &machine,
    ) {
        return Err(format!(
            "refused: {} line {} looks like {}; nothing was written",
            hit.path, hit.line, hit.kind
        ));
    }
    Ok(())
}

/// File one model-free fact entry into the session's current run on `stop`,
/// `session-end`, or `pre-compact` (#1779): records ONLY session, event,
/// current plan step, gate standings, subject commit, and draft character
/// count — NEVER any text of the model or draft body.
pub(super) fn write_fact_entry(
    ws: &Workspace,
    event: &str,
    session: &str,
    draft_doc: &Map<String, Value>,
    now: i64,
) {
    if crate::write::commit::setting(ws) != crate::write::commit::Setting::EachWrite {
        return;
    }
    let Some(run_id) =
        draft::text(draft_doc, "run").or_else(|| crate::declared::applies::current_in(ws))
    else {
        return;
    };
    let Some(rel_dir) = crate::workspace::seat::find_run_dir(&ws.root, &run_id) else {
        return;
    };
    let draft_chars = draft::body(draft_doc).map_or(0, |b| b.chars().count());
    let subject_commit = draft_doc
        .get("place")
        .and_then(|p| p.get("head"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let step = current_step_label(&ws.root, &rel_dir);
    let gates = gate_standings(&ws.root, &rel_dir);
    let mut lines = vec![
        format!("hook fact ({event})"),
        format!("session: {session}"),
    ];
    if let Some(s) = step {
        lines.push(format!("step: {s}"));
    }
    if !gates.is_empty() {
        lines.push(format!("gates: {}", gates.join(", ")));
    }
    if let Some(c) = subject_commit {
        lines.push(format!("subject_commit: {c}"));
    }
    lines.push(format!("draft_chars: {draft_chars} (kept locally)"));
    let stamp = time::stamp(now);
    let note = lines.join("\n");
    let body = crate::write::run::entry_file(&stamp, &note).into_bytes();
    let compact: String = stamp.chars().filter(|c| *c != '-' && *c != ':').collect();
    let hex = &crate::hex::hex(&Sha256::digest(&body))[..6];
    let rel_path = format!("{rel_dir}/checkpoints/{compact}-{hex}.md");
    let full = ws.root.join(&rel_path);
    if full.exists() {
        return;
    }
    if let Some(parent) = full.parent()
        && std::fs::create_dir_all(parent).is_err()
    {
        return;
    }
    if std::fs::write(&full, &body).is_err() {
        return;
    }
    let op = Op::Create {
        path: rel_path,
        bytes: body,
    };
    #[expect(
        clippy::let_underscore_must_use,
        reason = "hook fact entry commit is best-effort and must never fail the hook"
    )]
    let _ = crate::write::commit::made(ws, &format!("hook-{event}"), &[op]);
}

fn current_step_label(root: &Path, rel_dir: &str) -> Option<String> {
    let plan_dir = root.join(rel_dir).join("plan");
    let entries = std::fs::read_dir(&plan_dir).ok()?;
    let mut done = 0usize;
    let mut skipped = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("done-") {
            done += 1;
        } else if name.starts_with("skip-") {
            skipped += 1;
        }
    }
    (done > 0 || skipped > 0).then(|| format!("done={done} skipped={skipped}"))
}

fn gate_standings(root: &Path, rel_dir: &str) -> Vec<String> {
    let dir = root.join(rel_dir).join("gates");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names.truncate(8);
    names
}

/// Start a detached auto-sync child from `stop`, `session-end`, or `pre-compact`
/// while a sync is owed and the sync lock is free (zero extra Git spawns).
pub(super) fn maybe_trigger_sync(ws: &Workspace, event: &str) {
    let Some(repo) = &ws.repo else {
        return;
    };
    if !matches!(
        fast_owed(ws),
        FastOwed::Allowed {
            head_differs: true,
            ..
        }
    ) {
        return;
    }
    let state_dir = repo.git_dir.join("writfold");
    let Some(exe) = sync_binary() else {
        return;
    };
    let kb_str = ws.root.to_string_lossy().into_owned();
    if event == "stop" && std::env::var_os("WRITFOLD_SYNC_FOREGROUND").is_some() {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort foreground stop sync inside sandbox"
        )]
        let _ = std::process::Command::new(&exe)
            .args(["kb", "sync", "--quiet", "--kb", &kb_str])
            .current_dir(&ws.root)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        return;
    }
    if !sync_lock_free(&state_dir) {
        return;
    }
    let args = ["kb", "sync", "--child", "--kb", &kb_str];
    if writfold_runtime::process::spawn_detached(&exe, &args, &ws.root).is_ok() {
        log_spawn(&ws.root);
    }
}

fn sync_lock_free(state_dir: &Path) -> bool {
    if std::fs::create_dir_all(state_dir).is_err() {
        return false;
    }
    let Ok(file) = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(state_dir.join("sync.lock"))
    else {
        return false;
    };
    match file.try_lock() {
        Ok(()) => {
            #[expect(clippy::let_underscore_must_use, reason = "probe release")]
            let _ = file.unlock();
            true
        }
        Err(_) => false,
    }
}

fn sync_binary() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("WRITFOLD_SYNC_BIN").filter(|v| !v.is_empty()) {
        let path = PathBuf::from(p);
        return path.is_file().then_some(path);
    }
    let cur = std::env::current_exe().ok()?;
    let name = cur.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name == "writfold" {
        return Some(cur);
    }
    let sibling = cur.parent()?.join("writfold");
    if sibling.is_file() {
        return Some(sibling);
    }
    let parent_bin = cur.parent()?.parent()?.join("writfold");
    parent_bin.is_file().then_some(parent_bin)
}

fn log_spawn(kb_root: &Path) {
    let Some(log) = std::env::var_os("WRITFOLD_SYNC_SPAWN_LOG").filter(|v| !v.is_empty()) else {
        return;
    };
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log) {
        #[expect(clippy::let_underscore_must_use, reason = "best-effort test log")]
        let _ = writeln!(file, "spawn {}", kb_root.display());
    }
}

/// Produce a one-shot `systemMessage` when sync has failed for > 1 minute, or
/// once when it is well again (#1779).
pub(super) fn system_message(ws: &Workspace, now: i64) -> Option<String> {
    let state_dir = ws.repo.as_ref()?.git_dir.join("writfold");
    let mut st = SyncState::load_from(&state_dir)?;
    if !st.is_ok() {
        let age = if st.since > 0 && now >= st.since {
            now - st.since
        } else {
            0
        };
        if age >= FAIL_NOTIFY_SECS && !st.hook_notified_failed {
            st.hook_notified_failed = true;
            #[expect(clippy::let_underscore_must_use, reason = "best-effort flag")]
            let _ = st.save(&state_dir);
            return Some(format!(
                "writfold kb: sync={} since={} unpushed={} (run `writfold kb sync`)",
                st.status,
                format_age(age),
                st.unpushed
            ));
        }
        return None;
    }
    if st.hook_notify_recovered {
        st.hook_notify_recovered = false;
        #[expect(clippy::let_underscore_must_use, reason = "best-effort flag")]
        let _ = st.save(&state_dir);
        return Some("writfold kb: sync is well again".into());
    }
    None
}

/// Attach `"systemMessage"` to a hook's JSON stdout (creating a JSON object if
/// stdout was empty).
pub(super) fn with_system_message(mut out: HookOutput, msg: Option<String>) -> HookOutput {
    let Some(msg) = msg else {
        return out;
    };
    if out.stdout.trim().is_empty() {
        out.stdout = format!("{}\n", json!({ "systemMessage": msg }));
        return out;
    }
    if let Ok(Value::Object(mut obj)) = serde_json::from_str::<Value>(&out.stdout) {
        obj.insert("systemMessage".into(), Value::String(msg));
        out.stdout = format!("{}\n", Value::Object(obj));
    }
    out
}
