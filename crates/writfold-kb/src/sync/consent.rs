//! Operator push consent (`writfold kb sync --allow-push`) and per-sync
//! address/branch verification (#1779, RFC 2026-12-26 section 4 + 2026-12-27 rulings).
use crate::author::{Stamp, default_policy};
use crate::emit::Answers as _;
use crate::emit::{Answer, Frame, Output, Row};
use crate::error::{KbError, Result};
use crate::place::Place;
use crate::session::Session;
use crate::workspace::sync_config::{is_allowed, user_config_path, write_push_allow};
use crate::workspace::{GitTool, Workspace};
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use writfold_core::author::{Act, counts};
use writfold_runtime::git::{SyncRepo, SyncUpstream, kb_sync_upstream};

/// Verify before every automatic push that fetch and push addresses match and
/// `(push_url, remote_branch)` is listed in `[push] allow`.
pub fn verify_automatic_target(upstream: &SyncUpstream) -> std::result::Result<(), String> {
    let Some(fetch_url) = upstream.url.as_deref().filter(|u| !u.is_empty()) else {
        return Err("remote has no fetch URL configured".into());
    };
    let Some(push_url) = upstream.push_url.as_deref().filter(|u| !u.is_empty()) else {
        return Err("remote has no push URL configured".into());
    };
    if fetch_url != push_url {
        return Err(format!(
            "push address ({push_url}) differs from fetch address ({fetch_url}); automatic sync stopped"
        ));
    }
    if !is_allowed(push_url, &upstream.remote_branch) {
        return Err(format!(
            "push target \"{push_url} {}\" is not in user configuration [push] allow; automatic sync stopped",
            upstream.remote_branch
        ));
    }
    Ok(())
}

/// Execute `writfold kb sync --allow-push` (operator-only: `Act::AllowPush`,
/// class `Decides`, no policy key).
pub fn allow_push(ws: &Workspace, request: &Place, now: i64) -> Result<Output> {
    let Some(repo) = &ws.repo else {
        return Err(KbError::Refused("sync needs a KB under Git".into()));
    };
    if !crate::migrate::is_kb_own_repo(ws) {
        return Err(KbError::Refused(
            "sync --allow-push is refused in a repository that holds code as well: the branch is a person's"
                .into(),
        ));
    }
    let Some(branch) = crate::write::commit::note::branch(repo) else {
        return Err(KbError::Refused("HEAD is detached".into()));
    };
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let sync_repo = SyncRepo {
        git_dir: &repo.git_dir,
        work_tree: &repo.work_tree,
        timeout: Duration::from_secs(10),
    };
    let cancelled = AtomicBool::new(false);
    let Some(upstream) = kb_sync_upstream(&git, sync_repo, &branch, &cancelled)? else {
        return Err(KbError::Refused(format!(
            "branch {branch} has no upstream configured"
        )));
    };
    let Some(fetch_url) = upstream.url.as_deref().filter(|u| !u.is_empty()) else {
        return Err(KbError::Refused("remote has no URL configured".into()));
    };
    let push_url = upstream.push_url.as_deref().unwrap_or(fetch_url);
    if fetch_url != push_url {
        return Err(KbError::Refused(format!(
            "push address ({push_url}) differs from fetch address ({fetch_url}); refusing to allow automatic push"
        )));
    }
    let stamp = Stamp::for_workspace(ws);
    if !counts(&default_policy(), Act::AllowPush, stamp.witness) {
        let cfg_path = user_config_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "~/.config/writfold/config.toml".into());
        return Err(KbError::Refused(format!(
            "only the operator may allow automatic pushes; write this in {cfg_path}:\n[push]\nallow = [\"{push_url} {}\"]",
            upstream.remote_branch
        )));
    }
    let written = write_push_allow(push_url, &upstream.remote_branch)?;
    let session = Session::open(ws, Some(&tool), false, now)?;
    let mut answer = Answer::default();
    answer.rows.push(Row {
        kind: "sync",
        id: format!("{}/{}", upstream.remote, upstream.remote_branch),
        status: Some("allowed".into()),
        text: format!(
            "allowed automatic push for {push_url} {} in {}",
            upstream.remote_branch,
            written.display()
        ),
        ..Row::default()
    });
    answer.notes.push(format!(
        "everything on branch {}, including your own commits, will go out within seconds of any write",
        upstream.remote_branch
    ));
    answer.words.push(("sync", "allowed".into()));
    let frame = Frame {
        verb: "sync".into(),
        args: vec!["--allow-push".into()],
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}
