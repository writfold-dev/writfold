//! Bounded Git operations for `writfold kb sync` (#1778).
//!
//! Every call starts through [`super::start`] with [`Does::Sync`], hooks off,
//! no editor, no terminal prompt, and a hard deadline enforced by
//! [`crate::process::run`] (which owns a process group and kills the group on
//! timeout). Never rebases, never force-pushes.
use super::start::{self, At, Does, Env, Git};
use super::{GitBudgets, GitError, GitExecutable};
use crate::process::{self, ProcessError, ProcessLimits};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use writfold_domain::ByteCount;

/// Default hard bound for each network Git command (30 seconds, #1778).
pub const SYNC_TIMEOUT: Duration = Duration::from_secs(30);

/// Repository and timeout for one `kb sync` Git call.
#[derive(Clone, Copy, Debug)]
pub struct SyncRepo<'a> {
    pub git_dir: &'a Path,
    pub work_tree: &'a Path,
    pub timeout: Duration,
}

/// Configured upstream of the checked-out KB branch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncUpstream {
    pub remote: String,
    /// Short remote branch name (e.g. `main`).
    pub remote_branch: String,
    /// Local remote-tracking ref (e.g. `refs/remotes/origin/main`).
    pub tracking_ref: String,
    /// Effective fetch URL (`git remote get-url <remote>`).
    pub url: Option<String>,
    /// Effective push URL (`git remote get-url --push <remote>`).
    pub push_url: Option<String>,
}

/// Result of `git merge --no-edit`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MergeOutcome {
    Clean,
    /// Merge had conflicts; `git merge --abort` has already run.
    Conflict(Vec<String>),
    /// Uncommitted work-tree changes would be overwritten by the merge.
    DirtyTree(String),
}

/// Result of `git push` (never forced).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PushOutcome {
    Ok,
    /// Non-fast-forward / fetch-first rejection; caller may re-fetch & retry.
    Rejected(String),
    /// Remote refused the branch (e.g., hook rejected a new branch) or network error.
    Failed(String),
    /// Process exceeded its hard timeout and was killed.
    Timeout,
}

/// One remote `writfold-held/*` tracking ref.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemoteHeld {
    /// Full local tracking ref, e.g. `refs/remotes/origin/writfold-held/3f9a1b2c`.
    pub tracking_ref: String,
    /// Short remote branch name, e.g. `writfold-held/3f9a1b2c`.
    pub branch: String,
    /// Tip commit OID.
    pub oid: String,
}

fn budgets(timeout: Duration) -> Result<GitBudgets, GitError> {
    let stdout = ByteCount::new(8 * 1024 * 1024).map_err(|_| GitError::Malformed("sync budget"))?;
    let stderr = ByteCount::new(1024 * 1024).map_err(|_| GitError::Malformed("sync budget"))?;
    let blob = ByteCount::new(8 * 1024 * 1024).map_err(|_| GitError::Malformed("sync budget"))?;
    Ok(GitBudgets::new(stdout, stderr, blob, timeout))
}

pub(super) fn run_sync(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    args: &[&str],
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, GitError> {
    let (subcommand, rest) = args
        .split_first()
        .ok_or(GitError::Malformed("no subcommand"))?;
    let b = budgets(repo.timeout)?;
    let deadline = Instant::now()
        .checked_add(b.timeout)
        .ok_or(GitError::Malformed("deadline overflow"))?;
    process::check_stop(deadline, cancelled)?;
    let at = At::Repository {
        git_dir: repo.git_dir,
        work_tree: Some(repo.work_tree),
    };
    let mut cmd = start::start_by(
        Git::Admitted(git),
        Env::Operator,
        (at, deadline),
        Does::Sync,
        subcommand,
    )?;
    cmd.args(rest);
    let out = process::run(
        cmd.native()?,
        &[],
        ProcessLimits::new(b.stdout, b.stderr),
        deadline,
        cancelled,
        git.supervisor(),
    )?;
    Ok(out.stdout)
}

fn config_get(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    key: &str,
    cancelled: &AtomicBool,
) -> Result<Option<String>, GitError> {
    match run_sync(git, repo, &["config", "--get", key], cancelled) {
        Ok(bytes) => {
            let val = String::from_utf8_lossy(&bytes).trim().to_owned();
            Ok((!val.is_empty()).then_some(val))
        }
        Err(GitError::Process(ProcessError::Command {
            status: Some(1), ..
        })) => Ok(None),
        Err(other) => Err(other),
    }
}

/// Read the configured upstream of `branch` (short name, e.g. `main`), or
/// `None` if no upstream is configured.
pub fn kb_sync_upstream(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    branch: &str,
    cancelled: &AtomicBool,
) -> Result<Option<SyncUpstream>, GitError> {
    let Some(remote) = config_get(git, repo, &format!("branch.{branch}.remote"), cancelled)? else {
        return Ok(None);
    };
    let Some(merge) = config_get(git, repo, &format!("branch.{branch}.merge"), cancelled)? else {
        return Ok(None);
    };
    let remote_branch = merge
        .strip_prefix("refs/heads/")
        .unwrap_or(&merge)
        .to_owned();
    if remote_branch.is_empty() {
        return Ok(None);
    }
    let url = remote_url(git, repo, &remote, false, cancelled)?;
    let push_url = remote_url(git, repo, &remote, true, cancelled)?;
    let tracking_ref = format!("refs/remotes/{remote}/{remote_branch}");
    Ok(Some(SyncUpstream {
        remote,
        remote_branch,
        tracking_ref,
        url,
        push_url,
    }))
}

fn remote_url(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    remote: &str,
    push: bool,
    cancelled: &AtomicBool,
) -> Result<Option<String>, GitError> {
    let args: &[&str] = if push {
        &["remote", "get-url", "--push", remote]
    } else {
        &["remote", "get-url", remote]
    };
    match run_sync(git, repo, args, cancelled) {
        Ok(bytes) => {
            let val = String::from_utf8_lossy(&bytes).trim().to_owned();
            Ok((!val.is_empty()).then_some(val))
        }
        Err(GitError::Process(ProcessError::Command { .. })) => Ok(None),
        Err(other) => Err(other),
    }
}

/// Move a local ref (e.g. `refs/writfold/pushed/<remote>/<branch>`) to `oid`.
pub fn kb_sync_update_ref(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    refname: &str,
    oid: &str,
    cancelled: &AtomicBool,
) -> Result<(), GitError> {
    run_sync(git, repo, &["update-ref", refname, oid], cancelled)?;
    Ok(())
}

/// Resolve `rev` to its full commit OID, or `None` if absent.
pub fn kb_sync_rev_parse(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    rev: &str,
    cancelled: &AtomicBool,
) -> Result<Option<String>, GitError> {
    match run_sync(
        git,
        repo,
        &["rev-parse", "--verify", "--quiet", rev],
        cancelled,
    ) {
        Ok(out) => {
            let oid = String::from_utf8_lossy(&out).trim().to_owned();
            Ok((!oid.is_empty()).then_some(oid))
        }
        Err(GitError::Process(ProcessError::Command { .. })) => Ok(None),
        Err(other) => Err(other),
    }
}

/// Whether `ancestor` is an ancestor of `descendant`.
pub fn kb_sync_is_ancestor(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    ancestor: &str,
    descendant: &str,
    cancelled: &AtomicBool,
) -> Result<bool, GitError> {
    match run_sync(
        git,
        repo,
        &["merge-base", "--is-ancestor", ancestor, descendant],
        cancelled,
    ) {
        Ok(_) => Ok(true),
        Err(GitError::Process(ProcessError::Command {
            status: Some(1), ..
        })) => Ok(false),
        Err(other) => Err(other),
    }
}

/// Fetch `remote` (pruning deleted remote branches) within `repo.timeout`.
pub fn kb_sync_fetch(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    remote: &str,
    cancelled: &AtomicBool,
) -> Result<(), GitError> {
    run_sync(
        git,
        repo,
        &["fetch", "--prune", "--no-tags", remote],
        cancelled,
    )?;
    Ok(())
}

/// List commits in `range` (e.g. `A..B`), oldest first.
pub fn kb_sync_rev_list(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    range: &str,
    cancelled: &AtomicBool,
) -> Result<Vec<String>, GitError> {
    let out = run_sync(git, repo, &["rev-list", "--reverse", range], cancelled)?;
    Ok(String::from_utf8_lossy(&out)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect())
}

/// List paths changed between `from` and `to`.
pub fn kb_sync_diff_files(
    git: &GitExecutable<'_>,
    repo: SyncRepo<'_>,
    from: &str,
    to: &str,
    cancelled: &AtomicBool,
) -> Result<Vec<String>, GitError> {
    let out = run_sync(
        git,
        repo,
        &["diff-tree", "-r", "--name-only", "--no-commit-id", from, to],
        cancelled,
    )?;
    let mut paths: Vec<String> = String::from_utf8_lossy(&out)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    paths.sort();
    paths.dedup();
    Ok(paths)
}
