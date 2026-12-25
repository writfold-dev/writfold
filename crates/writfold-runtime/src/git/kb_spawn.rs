//! One Git command for the KB's verbs, as a read or as a write (#1442).
//!
//! Git itself can be ended by a signal that nothing here sent. The case
//! that was found: `status` maps a tracked file of more than 32 KiB to
//! compare its content, another process saves that file in place, which
//! truncates it first, and Git ends with SIGBUS and not a word on stderr.
//! A command that only reads is run once more then; a command that writes
//! never is, since what it had done by then is not known.
use super::kb::KbRepository;
use super::{GitBudgets, GitError, GitExecutable, command};
use crate::process::{self, ProcessError, ProcessLimits};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn once(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    args: &[&str],
    input: &[u8],
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, GitError> {
    let deadline = Instant::now()
        .checked_add(budgets.timeout)
        .ok_or(GitError::Malformed("deadline overflow"))?;
    let mut native = command::command(executable, repository.git_dir)?;
    if let Some(work_tree) = repository.work_tree {
        command::allowed(repository.git_dir, Some(work_tree))?;
        native
            .current_dir(work_tree)
            .arg("--work-tree")
            .arg(work_tree);
    }
    native.args(args);
    let output = process::run(
        &mut native,
        input,
        ProcessLimits::new(budgets.stdout, budgets.stderr),
        deadline,
        cancelled,
        executable.supervisor(),
    );
    match output {
        Ok(output) => Ok(output.stdout),
        Err(ProcessError::Signaled { signal, stderr }) => Err(GitError::Signaled {
            command: args.first().copied().unwrap_or_default().to_owned(),
            signal,
            stderr,
        }),
        Err(error) => Err(error.into()),
    }
}

/// A command that only reads: when a signal that Writfold did not send
/// ended it, it is run once more, and that try's answer or error stands.
pub(super) fn read(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    args: &[&str],
    input: &[u8],
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, GitError> {
    match once(executable, repository, args, input, budgets, cancelled) {
        Err(GitError::Signaled { .. }) => {
            once(executable, repository, args, input, budgets, cancelled)
        }
        other => other,
    }
}

/// A command that writes (a worktree made or removed, a checkout, an
/// `init`): run once, whatever ends it.
pub(super) fn write(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    args: &[&str],
    input: &[u8],
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, GitError> {
    once(executable, repository, args, input, budgets, cancelled)
}
