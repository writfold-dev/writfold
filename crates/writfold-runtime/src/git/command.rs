use super::{GitError, GitExecutable};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static BUILT: AtomicU64 = AtomicU64::new(0);

/// How many Git commands this process has built, for a test that holds a
/// verb to its number of processes.
pub fn commands_built() -> u64 {
    BUILT.load(Ordering::Relaxed)
}

/// Refuse a repository a contained command could have made ([`super::host`]).
pub(super) fn allowed(git_dir: &Path, work_tree: Option<&Path>) -> Result<(), GitError> {
    match super::host::allows(git_dir, work_tree) {
        true => Ok(()),
        false => Err(GitError::UnsupportedProfile(super::host::MADE_SINCE)),
    }
}

/// Shared closed-command environment. Never inherits credentials or Git config.
pub(super) fn command(
    executable: &GitExecutable<'_>,
    directory: &Path,
) -> Result<Command, GitError> {
    allowed(directory, None)?;
    let mut command = Command::new(executable.path()?);
    BUILT.fetch_add(1, Ordering::Relaxed);
    command.env_clear().current_dir(directory);
    for (key, value) in [
        ("PATH", ""),
        ("HOME", "/nonexistent"),
        ("XDG_CONFIG_HOME", "/nonexistent"),
        ("LC_ALL", "C"),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_CONFIG_SYSTEM", "/dev/null"),
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_NO_REPLACE_OBJECTS", "1"),
        ("GIT_NO_LAZY_FETCH", "1"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GIT_OPTIONAL_LOCKS", "0"),
        ("GIT_ATTR_NOSYSTEM", "1"),
        ("GIT_ALLOW_PROTOCOL", ""),
    ] {
        command.env(key, value);
    }
    command
        .arg("--no-replace-objects")
        .arg("--literal-pathspecs")
        .arg("--git-dir")
        .arg(directory);
    for setting in [
        "core.fsmonitor=false",
        "core.hooksPath=/dev/null",
        "maintenance.auto=false",
        "gc.auto=0",
        "core.pager=cat",
        "diff.external=",
        // A submodule's `.git` is a file in the tree: never run Git inside one.
        "diff.ignoreSubmodules=dirty",
        "protocol.allow=never",
        "core.attributesFile=/dev/null",
        "core.fsync=loose-object,reference",
        "core.fsyncMethod=fsync",
        "core.logAllRefUpdates=false",
    ] {
        command.arg("-c").arg(setting);
    }
    Ok(command)
}
