//! Held-branch publication, discovery, and cleanup for `kb sync` (#1778).
//!
//! When a merge stops (conflict, dirty tree, or automatic policy stop), the
//! clone still pushes its whole local tip (never forced, always secret-checked)
//! to `writfold-held/<clone-id>` so work is not stranded on an ephemeral
//! machine.
use super::secret::{HoldReason, check_push};
use crate::error::Result;
use crate::workspace::sync_state::HeldBranch;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use writfold_runtime::git::{
    GitExecutable, PushOutcome, SyncRepo, SyncUpstream, kb_sync_delete_remote_branch,
    kb_sync_diff_files, kb_sync_is_ancestor, kb_sync_push, kb_sync_remote_held, kb_sync_rev_list,
    kb_sync_rev_parse,
};

/// Result of attempting to save this clone's tip to a remote held branch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HeldPush {
    /// Pushed to `<remote>/<branch>`.
    Pushed { remote_branch: String },
    /// Secret check refused the push; nothing was pushed.
    Secret(HoldReason),
    /// Remote refused the new branch or transport failed.
    Failed(String),
}

/// Push `HEAD` to `writfold-held/<clone-id>` (never forced). If the remote
/// already holds a diverged `writfold-held/<clone-id>`, pick a fresh name
/// `writfold-held/<clone-id>-<short-head>` instead of forcing.
pub fn push_held(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    kb_root: &Path,
    upstream: &SyncUpstream,
    clone_id: &str,
    (base, published_override): (Option<&str>, Option<&str>),
    cancelled: &AtomicBool,
) -> Result<HeldPush> {
    if let Some(reason) = check_push(git, repo, kb_root, base, published_override, cancelled)? {
        return Ok(HeldPush::Secret(reason));
    }
    let head = kb_sync_rev_parse(git, repo, "HEAD", cancelled)?.unwrap_or_default();
    let short = head.get(..7).unwrap_or(&head);
    let candidates = [
        format!("writfold-held/{clone_id}"),
        format!("writfold-held/{clone_id}-{short}"),
        format!("writfold-held/{clone_id}-{short}-2"),
    ];
    for candidate in candidates {
        let refspec = format!("HEAD:refs/heads/{candidate}");
        match kb_sync_push(git, repo, &upstream.remote, &refspec, cancelled) {
            PushOutcome::Ok => {
                return Ok(HeldPush::Pushed {
                    remote_branch: format!("{}/{candidate}", upstream.remote),
                });
            }
            PushOutcome::Rejected(_) => continue,
            PushOutcome::Timeout => {
                return Ok(HeldPush::Failed("timeout".into()));
            }
            PushOutcome::Failed(why) => {
                return Ok(HeldPush::Failed(why));
            }
        }
    }
    Ok(HeldPush::Failed(
        "could not find a fast-forward held branch name".into(),
    ))
}

/// Scan `refs/remotes/<remote>/writfold-held/*` for branches with commits
/// that `main_ref` lacks, recording the commit count and touched run IDs.
pub fn discover_remote_held(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    upstream: &SyncUpstream,
    main_ref: &str,
    cancelled: &AtomicBool,
) -> Result<Vec<HeldBranch>> {
    let refs = kb_sync_remote_held(git, repo, &upstream.remote, cancelled)?;
    let mut out = Vec::new();
    for one in refs {
        let range = format!("{main_ref}..{}", one.tracking_ref);
        let Ok(commits) = kb_sync_rev_list(git, repo, &range, cancelled) else {
            continue;
        };
        if commits.is_empty() {
            continue;
        }
        let mut runs = BTreeSet::new();
        if let Ok(paths) = kb_sync_diff_files(git, repo, main_ref, &one.tracking_ref, cancelled) {
            for path in paths {
                if let Some(rp) = crate::layout::split_run_path(&path) {
                    runs.insert(rp.id.to_owned());
                }
            }
        }
        out.push(HeldBranch {
            branch: format!("{}/{}", upstream.remote, one.branch),
            commits: commits.len(),
            runs: runs.into_iter().collect(),
        });
    }
    Ok(out)
}

/// Delete this clone's own remote held branches once `HEAD` contains them.
pub fn cleanup_own_held(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    upstream: &SyncUpstream,
    clone_id: &str,
    cancelled: &AtomicBool,
) {
    let Ok(refs) = kb_sync_remote_held(git, repo, &upstream.remote, cancelled) else {
        return;
    };
    let exact = format!("writfold-held/{clone_id}");
    let prefix = format!("writfold-held/{clone_id}-");
    for one in refs {
        if one.branch != exact && !one.branch.starts_with(&prefix) {
            continue;
        }
        let merged = kb_sync_is_ancestor(git, repo, &one.oid, "HEAD", cancelled).unwrap_or(false);
        if merged {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "best-effort cleanup of merged held branch"
            )]
            let _ =
                kb_sync_delete_remote_branch(git, repo, &upstream.remote, &one.branch, cancelled);
        }
    }
}
