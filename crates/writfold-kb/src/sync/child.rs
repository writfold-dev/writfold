//! Detached auto-sync child loop and write-verb trigger (`spec/KbSync.tla`, #1779).
//!
//! No write waits for a push and no mark file decides whether a sync is owed:
//! owed is read from Git (`known..HEAD`), and the child implements the exact
//! `KbSync.tla` loop: window -> tip -> push -> record -> look -> release -> after.
use super::lock::SyncLock;
use super::report::resolve_timeout;
use super::{SyncOptions, run};
use crate::error::Result;
use crate::workspace::sync_config::{FastOwed, fast_owed, pushed_ref, resolve_ref};
use crate::workspace::{GitTool, Repo, Workspace};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use writfold_runtime::git::{
    GitExecutable, SyncRepo, SyncUpstream, kb_sync_rev_list, kb_sync_rev_parse, kb_sync_upstream,
};

/// Default quiet window after a write before pushing (5 seconds, #1779).
const DEFAULT_WINDOW_MS: u64 = 5_000;
const POLL_MS: u64 = 50;

/// Probe steps mirroring `spec/KbSync.tla` for fault-injection tests.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChildStep {
    AfterWindow,
    AfterTip,
    AfterPush,
    AfterRecord,
    AfterLook,
    AfterRelease,
}

pub type ChildProbe = fn(ChildStep);

pub fn no_child_probe(_: ChildStep) {}

/// Resolve quiet-window duration (`WRITFOLD_SYNC_WINDOW_MS` or 5000ms).
pub fn window_duration() -> Duration {
    if let Ok(ms) = std::env::var("WRITFOLD_SYNC_WINDOW_MS")
        && let Ok(n) = ms.trim().parse::<u64>()
    {
        return Duration::from_millis(n);
    }
    Duration::from_millis(DEFAULT_WINDOW_MS)
}

/// Count commits on `HEAD` absent from the last-seen remote ref (`known..HEAD`).
/// Returns `0` when up to date, behind, or reset to an ancestor of `known`.
pub fn owed_count(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    upstream: &SyncUpstream,
    cancelled: &AtomicBool,
) -> usize {
    let known = if upstream.url == upstream.push_url {
        kb_sync_rev_parse(git, repo, &upstream.tracking_ref, cancelled)
            .ok()
            .flatten()
            .or_else(|| {
                let wf = pushed_ref(&upstream.remote, &upstream.remote_branch);
                kb_sync_rev_parse(git, repo, &wf, cancelled).ok().flatten()
            })
    } else {
        let wf = pushed_ref(&upstream.remote, &upstream.remote_branch);
        kb_sync_rev_parse(git, repo, &wf, cancelled).ok().flatten()
    };
    let range = match known {
        Some(ref oid) => format!("{oid}..HEAD"),
        None => "HEAD".to_owned(),
    };
    kb_sync_rev_list(git, repo, &range, cancelled)
        .map(|v| v.len())
        .unwrap_or(0)
}

/// Wait out the quiet window, resetting when `HEAD` advances (so a burst of
/// writes becomes one push), capped at 3× the window.
fn wait_quiet_window(repo: &Repo, branch: &str, window: Duration) {
    if window.is_zero() {
        return;
    }
    let refname = format!("refs/heads/{branch}");
    let start = Instant::now();
    let max_wait = window.saturating_mul(3);
    let mut last_change = start;
    let mut last_oid = resolve_ref(&repo.git_dir, &refname);
    loop {
        let now = Instant::now();
        if now.duration_since(last_change) >= window || now.duration_since(start) >= max_wait {
            break;
        }
        let step = Duration::from_millis(POLL_MS)
            .min(window.saturating_sub(now.duration_since(last_change)));
        std::thread::sleep(step);
        let cur = resolve_ref(&repo.git_dir, &refname);
        if cur != last_oid {
            last_oid = cur;
            last_change = Instant::now();
        }
    }
}

/// Run the child sync state machine (`spec/KbSync.tla`):
/// acquire lock -> window -> loop (tip -> push/record -> look) -> release -> after.
pub fn run_child_with_probe(
    ws: &Workspace,
    opts: &SyncOptions,
    now: i64,
    probe: ChildProbe,
) -> Result<()> {
    let Some(repo) = &ws.repo else {
        return Ok(());
    };
    if !crate::migrate::is_kb_own_repo(ws) {
        return Ok(());
    }
    let state_dir = repo.git_dir.join("writfold");
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let window = opts.window.unwrap_or_else(window_duration);
    let mut first = true;
    loop {
        let Some(lock) = SyncLock::try_acquire(&state_dir)? else {
            return Ok(());
        };
        if first {
            if let Some(branch) = crate::write::commit::note::branch(repo) {
                wait_quiet_window(repo, &branch, window);
            }
            probe(ChildStep::AfterWindow);
            first = false;
        }
        let failed = child_locked_loop(ws, repo, &state_dir, &git, opts, now, probe)?;
        drop(lock);
        probe(ChildStep::AfterRelease);
        if failed || !still_owed(repo, &git, opts) {
            return Ok(());
        }
    }
}

fn child_locked_loop(
    ws: &Workspace,
    repo: &Repo,
    state_dir: &Path,
    git: &GitExecutable<'_>,
    opts: &SyncOptions,
    now: i64,
    probe: ChildProbe,
) -> Result<bool> {
    let sync_repo = SyncRepo {
        git_dir: &repo.git_dir,
        work_tree: &repo.work_tree,
        timeout: resolve_timeout(opts.timeout),
    };
    let cancelled = AtomicBool::new(false);
    let auto_opts = SyncOptions {
        quiet: true,
        automatic: true,
        publish: opts.publish.clone(),
        timeout: opts.timeout,
        window: None,
        probe: opts.probe,
        allow_push: false,
        child: false,
    };
    loop {
        let Some(branch) = crate::write::commit::note::branch(repo) else {
            return Ok(true);
        };
        let Some(upstream) = kb_sync_upstream(git, sync_repo, &branch, &cancelled)? else {
            return Ok(true);
        };
        let snap = kb_sync_rev_parse(git, sync_repo, "HEAD", &cancelled)?;
        probe(ChildStep::AfterTip);
        if owed_count(git, sync_repo, &upstream, &cancelled) == 0 {
            return Ok(false);
        }
        let outcome = run::run_locked(ws, repo, state_dir, git, &auto_opts, now)?;
        probe(ChildStep::AfterPush);
        if outcome.status != "ok" {
            return Ok(true);
        }
        probe(ChildStep::AfterRecord);
        let cur = kb_sync_rev_parse(git, sync_repo, "HEAD", &cancelled)?;
        let more = cur != snap || owed_count(git, sync_repo, &upstream, &cancelled) > 0;
        probe(ChildStep::AfterLook);
        if !more {
            return Ok(false);
        }
    }
}

fn still_owed(repo: &Repo, git: &GitExecutable<'_>, opts: &SyncOptions) -> bool {
    let Some(branch) = crate::write::commit::note::branch(repo) else {
        return false;
    };
    let sync_repo = SyncRepo {
        git_dir: &repo.git_dir,
        work_tree: &repo.work_tree,
        timeout: resolve_timeout(opts.timeout),
    };
    let cancelled = AtomicBool::new(false);
    let Ok(Some(upstream)) = kb_sync_upstream(git, sync_repo, &branch, &cancelled) else {
        return false;
    };
    owed_count(git, sync_repo, &upstream, &cancelled) > 0
}

/// Called after a write verb commits on `ws`: starts ONE detached child when
/// allowed and the sync lock is free. Zero Git spawns.
pub fn trigger_after_write(ws: &Workspace, _now: i64) {
    let Some(repo) = &ws.repo else {
        return;
    };
    let state_dir = repo.git_dir.join("writfold");
    if matches!(
        fast_owed(ws),
        FastOwed::Allowed {
            head_differs: true,
            ..
        }
    ) {
        maybe_spawn_child(&state_dir, &ws.root);
    }
}

/// Called by stop / session-end / pre-compact hooks while a sync is owed.
/// Zero extra Git spawns when nothing is owed or lock is held.
pub fn trigger_from_hook(ws: &Workspace, event: &str, now: i64) {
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
    if event == "stop" && std::env::var_os("WRITFOLD_SYNC_FOREGROUND").is_some() {
        let _ = run_child_with_probe(
            ws,
            &SyncOptions {
                quiet: true,
                automatic: true,
                timeout: Some(Duration::from_secs(5)),
                ..Default::default()
            },
            now,
            no_child_probe,
        );
        return;
    }
    maybe_spawn_child(&state_dir, &ws.root);
}

fn maybe_spawn_child(state_dir: &Path, kb_root: &Path) {
    let Ok(Some(lock)) = SyncLock::try_acquire(state_dir) else {
        return;
    };
    drop(lock);
    let Some(exe) = sync_binary() else {
        return;
    };
    let kb_str = kb_root.to_string_lossy().into_owned();
    let args = ["kb", "sync", "--child", "--kb", &kb_str];
    if writfold_runtime::process::spawn_detached(&exe, &args, kb_root).is_ok() {
        log_spawn(kb_root);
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
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
    {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "test diagnostic log is best-effort"
        )]
        let _ = writeln!(file, "spawn {}", kb_root.display());
    }
}
