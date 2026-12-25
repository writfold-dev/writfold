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

/// The time one command of the KB has, counted once: a second start does
/// not get a second budget (in a guard hook that would be more than the
/// hook has).
fn until(budgets: GitBudgets) -> Result<Instant, GitError> {
    Instant::now()
        .checked_add(budgets.timeout)
        .ok_or(GitError::Malformed("deadline overflow"))
}

/// The error of a Git command, with the command's name when a signal
/// ended it.
fn named(args: &[&str], error: ProcessError) -> GitError {
    match error {
        ProcessError::Signaled { signal, stderr } => GitError::Signaled {
            command: args.first().copied().unwrap_or_default().to_owned(),
            signal,
            stderr,
        },
        error => error.into(),
    }
}

/// `start`, and once more when a signal that Writfold did not send ended
/// it and `deadline` has not passed; after it the first error stands.
fn twice(
    deadline: Instant,
    mut start: impl FnMut() -> Result<Vec<u8>, GitError>,
) -> Result<Vec<u8>, GitError> {
    match start() {
        Err(GitError::Signaled { .. }) if Instant::now() < deadline => start(),
        other => other,
    }
}

fn once(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    args: &[&str],
    input: &[u8],
    (budgets, deadline): (GitBudgets, Instant),
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, GitError> {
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
    output
        .map(|output| output.stdout)
        .map_err(|error| named(args, error))
}

/// A command that only reads: when a signal that Writfold did not send
/// ended it, it is run once more within the same time, and that try's
/// answer or error stands.
pub(super) fn read(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    args: &[&str],
    input: &[u8],
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, GitError> {
    let within = (budgets, until(budgets)?);
    twice(within.1, || {
        once(executable, repository, args, input, within, cancelled)
    })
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
    let within = (budgets, until(budgets)?);
    once(executable, repository, args, input, within, cancelled)
}

#[cfg(test)]
mod tests;
