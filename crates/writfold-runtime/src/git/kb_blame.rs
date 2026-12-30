//! Supervised Git blame and single-commit `-U0` diff-tree reads for
//! `writfold kb why PATH:LINE` (#1405). Every spawn goes through
//! [`super::kb_spawn::read`] (`writfold_runtime::git::start`).
use super::kb::KbRepository;
use super::kb_spawn::read;
use super::{GitBudgets, GitError, GitExecutable};
use std::sync::atomic::AtomicBool;

/// Run `git blame --porcelain -L <line>,<line> -- <path>` against `repository`
/// and return the raw stdout bytes.
pub fn kb_blame_line(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    path: &str,
    line: u32,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, GitError> {
    let range = format!("{line},{line}");
    read(
        executable,
        repository,
        &["blame", "--porcelain", "-L", &range, "--", path],
        &[],
        budgets,
        cancelled,
    )
}

/// Run `git diff-tree -r --root -p -U0 --no-commit-id --no-renames <commit> -- <path>`
/// against `repository` and return the raw stdout bytes.
pub fn kb_diff_tree_u0(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    commit: &str,
    path: &str,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, GitError> {
    read(
        executable,
        repository,
        &[
            "diff-tree",
            "-r",
            "--root",
            "-p",
            "-U0",
            "--no-commit-id",
            "--no-renames",
            commit,
            "--",
            path,
        ],
        &[],
        budgets,
        cancelled,
    )
}
