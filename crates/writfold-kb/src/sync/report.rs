//! Stopping, held-branch fallback, and local `sync.json` persistence (#1778).
use super::Outcome;
use super::held::{HeldPush, push_held};
use super::secret::HoldReason;
use crate::error::Result;
use crate::workspace::sync_state::{HeldBranch, SyncState};
use crate::workspace::{Repo, Workspace};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use writfold_runtime::git::{GitError, GitExecutable, SYNC_TIMEOUT, SyncRepo, SyncUpstream};
use writfold_runtime::process::ProcessError;

/// Parameters for persisting a stopped or failed sync state.
pub(super) struct StopRecord<'a> {
    pub state_dir: &'a Path,
    pub prev: Option<&'a SyncState>,
    pub status: &'a str,
    pub detail: Option<String>,
    pub unpushed: usize,
    pub held_branch: Option<String>,
    pub held_status: Option<String>,
    pub remote_held: Vec<HeldBranch>,
    pub now: i64,
}

pub(super) fn save_stop(rec: StopRecord<'_>) -> Result<Outcome> {
    let same = rec.prev.is_some_and(|p| p.status == rec.status);
    let since = if same {
        rec.prev
            .map_or(rec.now, |p| if p.since > 0 { p.since } else { rec.now })
    } else {
        rec.now
    };
    let tries = if same {
        rec.prev.map_or(1, |p| p.tries.saturating_add(1))
    } else {
        1
    };
    SyncState {
        status: rec.status.to_owned(),
        detail: rec.detail.clone(),
        since,
        tries,
        unpushed: rec.unpushed,
        oldest_unpushed: rec.prev.map_or(0, |p| p.oldest_unpushed),
        held_branch: rec.held_branch.clone(),
        held_status: rec.held_status.clone(),
        remote_held: rec.remote_held.clone(),
        last_remote_tip: rec.prev.and_then(|p| p.last_remote_tip.clone()),
        updated: rec.now,
        hook_notified_failed: rec.prev.is_some_and(|p| p.hook_notified_failed),
        hook_notify_recovered: false,
        wrong_branch_commits: rec.prev.map_or(0, |p| p.wrong_branch_commits),
        wrong_branch_name: rec.prev.and_then(|p| p.wrong_branch_name.clone()),
    }
    .save(rec.state_dir)?;
    let mut notes = Vec::new();
    if let Some(d) = rec.detail {
        notes.push(format!("sync={}: {d}", rec.status));
    }
    if let Some(h) = rec.held_branch {
        notes.push(format!("saved local tip to held branch {h}"));
    } else if rec.held_status.as_deref() == Some("failed") {
        notes.push("held=failed: could not push held branch to remote".into());
    }
    Ok(Outcome {
        status: rec.status.to_owned(),
        pulled: 0,
        pushed: 0,
        upstream_label: None,
        policy_changed: Vec::new(),
        remote_held: rec.remote_held,
        notes,
        flagged: true,
    })
}

pub(super) fn record_hold(
    state_dir: &Path,
    prev: Option<&SyncState>,
    reason: HoldReason,
    unpushed: usize,
    remote_held: Vec<HeldBranch>,
    now: i64,
) -> Result<Outcome> {
    match reason {
        HoldReason::Secret { commit, hit } => {
            let short = commit.get(..7).unwrap_or(&commit);
            let detail = format!(
                "{}:{} looks like {} (commit {short}); next: writfold kb sync --publish {short}",
                hit.path, hit.line, hit.kind
            );
            save_stop(StopRecord {
                state_dir,
                prev,
                status: "held:secret",
                detail: Some(detail),
                unpushed,
                held_branch: None,
                held_status: Some("secret".into()),
                remote_held,
                now,
            })
        }
        HoldReason::PlanPart { run, detail } => save_stop(StopRecord {
            state_dir,
            prev,
            status: "held:plan-part",
            detail: Some(format!("run {run}: {detail}")),
            unpushed,
            held_branch: None,
            held_status: None,
            remote_held,
            now,
        }),
    }
}

/// Push the clone's local tip to a held branch when a merge stops, then save
/// the stopped status in `sync.json`.
pub(super) struct HeldFallback<'a> {
    pub ws: &'a Workspace,
    pub state_dir: &'a Path,
    pub git: &'a GitExecutable<'a>,
    pub repo: SyncRepo<'a>,
    pub upstream: &'a SyncUpstream,
    pub cid: &'a str,
    pub tip: &'a str,
    pub prev: Option<&'a SyncState>,
    pub publish: Option<&'a str>,
    pub cancelled: &'a AtomicBool,
    pub now: i64,
}

pub(super) fn stop_with_held(
    fb: &HeldFallback<'_>,
    status: &str,
    detail: String,
    unpushed: usize,
    remote_held: Vec<HeldBranch>,
) -> Result<Outcome> {
    if unpushed == 0 {
        return save_stop(StopRecord {
            state_dir: fb.state_dir,
            prev: fb.prev,
            status,
            detail: Some(detail),
            unpushed: 0,
            held_branch: None,
            held_status: None,
            remote_held,
            now: fb.now,
        });
    }
    match push_held(
        fb.git,
        fb.repo,
        &fb.ws.root,
        fb.upstream,
        fb.cid,
        (Some(fb.tip), fb.publish),
        fb.cancelled,
    )? {
        HeldPush::Pushed { remote_branch } => save_stop(StopRecord {
            state_dir: fb.state_dir,
            prev: fb.prev,
            status,
            detail: Some(detail),
            unpushed,
            held_branch: Some(remote_branch),
            held_status: Some("ok".into()),
            remote_held,
            now: fb.now,
        }),
        HeldPush::Secret(reason) => {
            record_hold(fb.state_dir, fb.prev, reason, unpushed, remote_held, fb.now)
        }
        HeldPush::Failed(_) => save_stop(StopRecord {
            state_dir: fb.state_dir,
            prev: fb.prev,
            status,
            detail: Some(detail),
            unpushed,
            held_branch: None,
            held_status: Some("failed".into()),
            remote_held,
            now: fb.now,
        }),
    }
}

pub(super) fn resolve_timeout(override_timeout: Option<Duration>) -> Duration {
    if let Some(t) = override_timeout {
        return t;
    }
    if let Ok(ms) = std::env::var("WRITFOLD_SYNC_TIMEOUT_MS")
        && let Ok(n) = ms.trim().parse::<u64>()
        && n > 0
    {
        return Duration::from_millis(n);
    }
    SYNC_TIMEOUT
}

pub(super) fn git_busy_marker(repo: &Repo) -> Option<&'static str> {
    const MARKERS: [(&str, &str); 7] = [
        ("MERGE_HEAD", "a merge is open"),
        ("CHERRY_PICK_HEAD", "a cherry-pick is open"),
        ("REVERT_HEAD", "a revert is open"),
        ("BISECT_LOG", "a bisect is running"),
        ("rebase-merge", "a rebase is open"),
        ("rebase-apply", "a rebase or am is open"),
        ("sequencer", "a sequencer operation is open"),
    ];
    MARKERS
        .iter()
        .find(|(f, _)| repo.git_dir.join(f).exists())
        .map(|(_, why)| *why)
}

pub(super) fn previous_remote_tip(
    prev: Option<&SyncState>,
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    upstream: &SyncUpstream,
    cancelled: &AtomicBool,
) -> Option<String> {
    let wf = crate::workspace::sync_config::pushed_ref(&upstream.remote, &upstream.remote_branch);
    prev.and_then(|p| p.last_remote_tip.clone())
        .or_else(|| {
            writfold_runtime::git::kb_sync_rev_parse(git, repo, &upstream.tracking_ref, cancelled)
                .ok()
                .flatten()
        })
        .or_else(|| {
            writfold_runtime::git::kb_sync_rev_parse(git, repo, &wf, cancelled)
                .ok()
                .flatten()
        })
}

pub(super) fn is_timeout(err: &GitError) -> bool {
    matches!(err, GitError::Process(ProcessError::Deadline))
}

/// Complete a successful sync: clean up own held branch, refresh remote held
/// branches, run `git maintenance run --auto` after a push, and save `sync.json`.
pub(super) fn finish_ok(
    fb: &HeldFallback<'_>,
    pulled: usize,
    pushed: usize,
    policy_changed: Vec<String>,
    mut remote_held: Vec<HeldBranch>,
) -> Result<Outcome> {
    super::held::cleanup_own_held(fb.git, fb.repo, fb.upstream, fb.cid, fb.cancelled);
    let head = writfold_runtime::git::kb_sync_rev_parse(fb.git, fb.repo, "HEAD", fb.cancelled)?;
    if let Some(ref h) = head {
        let wf_ref = crate::workspace::sync_config::pushed_ref(
            &fb.upstream.remote,
            &fb.upstream.remote_branch,
        );
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort update of last-pushed ref after remote accepted tip"
        )]
        let _ =
            writfold_runtime::git::kb_sync_update_ref(fb.git, fb.repo, &wf_ref, h, fb.cancelled);
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort refresh of remote held refs after deleting own"
        )]
        let _ = writfold_runtime::git::kb_sync_fetch(
            fb.git,
            fb.repo,
            &fb.upstream.remote,
            fb.cancelled,
        );
        remote_held =
            super::held::discover_remote_held(fb.git, fb.repo, fb.upstream, h, fb.cancelled)?;
    }
    if pushed > 0 {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "auto-maintenance after push is best-effort"
        )]
        let _ = writfold_runtime::git::kb_sync_maintenance(fb.git, fb.repo, fb.cancelled);
    }
    let was_notified = fb.prev.is_some_and(|p| p.hook_notified_failed);
    SyncState {
        status: "ok".into(),
        detail: None,
        since: 0,
        tries: 0,
        unpushed: 0,
        oldest_unpushed: 0,
        held_branch: None,
        held_status: None,
        remote_held: remote_held.clone(),
        last_remote_tip: head,
        updated: fb.now,
        hook_notified_failed: false,
        hook_notify_recovered: was_notified,
        wrong_branch_commits: 0,
        wrong_branch_name: None,
    }
    .save(fb.state_dir)?;
    Ok(Outcome {
        status: "ok".into(),
        pulled,
        pushed,
        upstream_label: Some(format!(
            "{}/{}",
            fb.upstream.remote, fb.upstream.remote_branch
        )),
        policy_changed,
        remote_held,
        notes: Vec::new(),
        flagged: false,
    })
}
