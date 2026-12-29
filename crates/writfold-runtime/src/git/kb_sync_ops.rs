//! Merge, push, blob read, held-branch listing, and auto-maintenance for
//! `writfold kb sync` (#1778).
use super::kb_sync::{MergeOutcome, PushOutcome, RemoteHeld, SyncRepo, run_sync};
use super::{GitError, GitExecutable};
use crate::process::ProcessError;
use std::sync::atomic::AtomicBool;

/// List paths added or modified by a single commit `oid`.
pub fn kb_sync_commit_paths(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    oid: &str,
    cancelled: &AtomicBool,
) -> Result<Vec<String>, GitError> {
    let out = run_sync(
        git,
        repo,
        &[
            "diff-tree",
            "--no-commit-id",
            "--name-only",
            "-r",
            "--root",
            "--diff-filter=AM",
            oid,
        ],
        cancelled,
    )?;
    Ok(String::from_utf8_lossy(&out)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect())
}

/// Read the blob bytes at `<oid>:<path>`.
pub fn kb_sync_cat_file(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    oid: &str,
    path: &str,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, GitError> {
    let spec = format!("{oid}:{path}");
    run_sync(git, repo, &["cat-file", "-p", &spec], cancelled)
}

/// Merge `target` into `HEAD` with `--no-edit` (never rebase). On conflict,
/// aborts the merge cleanly before returning [`MergeOutcome::Conflict`].
pub fn kb_sync_merge(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    target: &str,
    cancelled: &AtomicBool,
) -> Result<MergeOutcome, GitError> {
    match run_sync(git, repo, &["merge", "--no-edit", target], cancelled) {
        Ok(_) => Ok(MergeOutcome::Clean),
        Err(GitError::Process(ProcessError::Command { stderr, .. })) => {
            let err_text = String::from_utf8_lossy(&stderr).into_owned();
            if repo.git_dir.join("MERGE_HEAD").exists() {
                let mut paths = unmerged_paths(git, repo, cancelled);
                if paths.is_empty() {
                    paths = conflicted_paths(&err_text);
                }
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "best-effort abort after conflict detection"
                )]
                let _ = run_sync(git, repo, &["merge", "--abort"], cancelled);
                return Ok(MergeOutcome::Conflict(paths));
            }
            if err_text.contains("would be overwritten by merge")
                || err_text.contains("untracked working tree files would be overwritten")
                || err_text.contains("local changes to the following files")
            {
                return Ok(MergeOutcome::DirtyTree(err_text));
            }
            Err(GitError::Refused(format!(
                "git merge failed: {}",
                err_text.trim()
            )))
        }
        Err(other) => Err(other),
    }
}

fn unmerged_paths(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    cancelled: &AtomicBool,
) -> Vec<String> {
    let Ok(out) = run_sync(git, repo, &["ls-files", "-u"], cancelled) else {
        return Vec::new();
    };
    let mut paths: Vec<String> = String::from_utf8_lossy(&out)
        .lines()
        .filter_map(|line| line.split_once('\t').map(|(_, p)| p.trim().to_owned()))
        .filter(|p| !p.is_empty())
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

fn conflicted_paths(output: &str) -> Vec<String> {
    let mut paths = Vec::new();
    for line in output.lines() {
        if let Some(rest) = line.split("Merge conflict in ").nth(1) {
            let p = rest.trim();
            if !p.is_empty() {
                paths.push(p.to_owned());
            }
        }
    }
    paths.sort();
    paths.dedup();
    paths
}

/// Push `refspec` (never forced, never tags or other branches) to `remote`.
pub fn kb_sync_push(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    remote: &str,
    refspec: &str,
    cancelled: &AtomicBool,
) -> PushOutcome {
    match run_sync(
        git,
        repo,
        &["push", "--no-follow-tags", "--no-tags", remote, refspec],
        cancelled,
    ) {
        Ok(_) => PushOutcome::Ok,
        Err(GitError::Process(ProcessError::Deadline)) => PushOutcome::Timeout,
        Err(GitError::Process(ProcessError::Command { stderr, .. })) => {
            let err_text = String::from_utf8_lossy(&stderr).into_owned();
            if err_text.contains("[rejected]")
                || err_text.contains("non-fast-forward")
                || err_text.contains("fetch first")
            {
                PushOutcome::Rejected(err_text)
            } else {
                PushOutcome::Failed(err_text)
            }
        }
        Err(other) => PushOutcome::Failed(other.to_string()),
    }
}

/// Delete a remote branch (`git push <remote> --delete <branch>`).
pub fn kb_sync_delete_remote_branch(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    remote: &str,
    branch: &str,
    cancelled: &AtomicBool,
) -> Result<(), GitError> {
    run_sync(git, repo, &["push", remote, "--delete", branch], cancelled)?;
    Ok(())
}

/// List remote-tracking held branches under `refs/remotes/<remote>/writfold-held/`.
pub fn kb_sync_remote_held(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    remote: &str,
    cancelled: &AtomicBool,
) -> Result<Vec<RemoteHeld>, GitError> {
    let prefix = format!("refs/remotes/{remote}/writfold-held/");
    let out = run_sync(
        git,
        repo,
        &[
            "for-each-ref",
            "--format=%(refname)%09%(objectname)",
            &prefix,
        ],
        cancelled,
    )?;
    let strip = format!("refs/remotes/{remote}/");
    let mut held = Vec::new();
    for line in String::from_utf8_lossy(&out).lines() {
        let Some((refname, oid)) = line.split_once('\t') else {
            continue;
        };
        let Some(branch) = refname.strip_prefix(&strip) else {
            continue;
        };
        held.push(RemoteHeld {
            tracking_ref: refname.to_owned(),
            branch: branch.to_owned(),
            oid: oid.trim().to_owned(),
        });
    }
    held.sort_by(|a, b| a.branch.cmp(&b.branch));
    Ok(held)
}

/// Run `git maintenance run --auto` after a push (#1778).
pub fn kb_sync_maintenance(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    cancelled: &AtomicBool,
) -> Result<(), GitError> {
    run_sync(git, repo, &["maintenance", "run", "--auto"], cancelled)?;
    Ok(())
}
