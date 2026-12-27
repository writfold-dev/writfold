//! One Git command for the KB's verbs, as a read or as a write (#1442).
//!
//! Git itself can be ended by a signal that nothing here sent. The case
//! that was found: `status` maps a tracked file of more than 32 KiB to
//! compare its content, another process saves that file in place, which
//! truncates it first, and Git ends with SIGBUS and not a word on stderr.
//! A command that only reads is run once more then; a command that writes
//! never is, since what it had done by then is not known.
use super::kb::KbRepository;
use super::reads;
use super::start::{self, At, Does, Env, Git};
use super::{GitBudgets, GitError, GitExecutable};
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
    (writes, cancelled): (Option<&[(&str, &str)]>, &AtomicBool),
) -> Result<Vec<u8>, GitError> {
    let (subcommand, rest) = args
        .split_first()
        .ok_or(GitError::Malformed("no subcommand"))?;
    let at = At::Repository {
        git_dir: repository.git_dir,
        work_tree: repository.work_tree,
    };
    let does = match writes {
        Some(_) => Does::Writes(repository.programs),
        None => Does::reading(subcommand, rest, repository.programs),
    };
    // A read whose time is over starts nothing, its listing included.
    let deadline = match writes {
        Some(_) => deadline,
        None => reads::by(deadline),
    };
    process::check_stop(deadline, cancelled).map_err(|error| named(args, error))?;
    let from = Git::Admitted(executable);
    let mut git = start::start_by(from, Env::Closed, (at, deadline), does, subcommand)?;
    for (key, value) in writes.unwrap_or_default() {
        git.setting(key, value);
    }
    git.args(rest);
    let output = process::run(
        git.native()?,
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
        once(
            executable,
            repository,
            args,
            input,
            within,
            (None, cancelled),
        )
    })
}

/// [`read`] with settings of the call's own.
pub(super) fn read_set(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    (settings, args): (&[(&str, &str)], &[&str]),
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, GitError> {
    let within = (budgets, until(budgets)?);
    let (subcommand, rest) = args
        .split_first()
        .ok_or(GitError::Malformed("no subcommand"))?;
    let at = At::Repository {
        git_dir: repository.git_dir,
        work_tree: repository.work_tree,
    };
    let does = Does::reading(subcommand, rest, repository.programs);
    let deadline = reads::by(within.1);
    process::check_stop(deadline, cancelled).map_err(|error| named(args, error))?;
    let from = Git::Admitted(executable);
    let mut git = start::start_by(from, Env::Closed, (at, deadline), does, subcommand)?;
    for (key, value) in settings {
        git.setting(key, value);
    }
    git.args(rest);
    process::run(
        git.native()?,
        &[],
        ProcessLimits::new(budgets.stdout, budgets.stderr),
        deadline,
        cancelled,
        executable.supervisor(),
    )
    .map(|output| output.stdout)
    .map_err(|error| named(args, error))
}

/// A command that reads, in the environment the operator has: who they are
/// and what their own configuration sets.
pub(super) fn read_as_operator(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    args: &[&str],
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, GitError> {
    let (subcommand, rest) = args
        .split_first()
        .ok_or(GitError::Malformed("no subcommand"))?;
    let at = At::Repository {
        git_dir: repository.git_dir,
        work_tree: repository.work_tree,
    };
    let does = Does::reading(subcommand, rest, repository.programs);
    let deadline = reads::by(until(budgets)?);
    process::check_stop(deadline, cancelled).map_err(|error| named(args, error))?;
    let from = Git::Admitted(executable);
    // What decides which configuration is read, and no search path: none of
    // these starts a program.
    let passed: Vec<_> = std::env::vars_os()
        .filter(|(name, _)| {
            let name = name.to_string_lossy();
            ["HOME", "XDG_CONFIG_HOME", "EMAIL"].contains(&name.as_ref())
                || name.starts_with("GIT_")
        })
        .collect();
    let env = Env::Given(&passed);
    let mut git = start::start_by(from, env, (at, deadline), does, subcommand)?;
    git.args(rest);
    process::run(
        git.native()?,
        &[],
        ProcessLimits::new(budgets.stdout, budgets.stderr),
        deadline,
        cancelled,
        executable.supervisor(),
    )
    .map(|output| output.stdout)
    .map_err(|error| named(args, error))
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
    write_set(
        executable,
        repository,
        (&[], args),
        input,
        budgets,
        cancelled,
    )
}

/// [`write`] with settings of the call's own (`-c KEY=VALUE`), each one
/// of those a caller may add.
pub(super) fn write_set(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    (settings, args): (&[(&str, &str)], &[&str]),
    input: &[u8],
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, GitError> {
    let within = (budgets, until(budgets)?);
    once(
        executable,
        repository,
        args,
        input,
        within,
        (Some(settings), cancelled),
    )
}

#[cfg(test)]
mod tests;
