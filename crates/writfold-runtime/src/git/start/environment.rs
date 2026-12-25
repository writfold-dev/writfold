//! The environment a Git starts with.
use std::ffi::{OsStr, OsString};
use std::process::Command;

/// Whose environment.
#[derive(Clone, Copy, Debug)]
pub enum Env<'a> {
    /// None of anybody's, and no configuration but the repository's: the
    /// KB's reads.
    Closed,
    /// The operator's, as this process has it.
    Operator,
    /// These and no others.
    Given(&'a [(OsString, OsString)]),
}

/// Git's own variables that stay: who commits, where the operator's
/// configuration is, and what signing, credentials and proxies use. Every
/// other `GIT_` name is cleared.
pub const KEPT: [&str; 19] = [
    "GIT_AUTHOR_DATE",
    "GIT_AUTHOR_EMAIL",
    "GIT_AUTHOR_NAME",
    "GIT_COMMITTER_DATE",
    "GIT_COMMITTER_EMAIL",
    "GIT_COMMITTER_NAME",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_NOSYSTEM",
    "GIT_CONFIG_SYSTEM",
    "GIT_ASKPASS",
    "GIT_SSH",
    "GIT_SSH_COMMAND",
    "GIT_SSH_VARIANT",
    "GIT_PROXY_COMMAND",
    "GIT_SSL_CAINFO",
    "GIT_SSL_CAPATH",
    "GIT_SSL_CERT",
    "GIT_SSL_KEY",
    "GIT_CEILING_DIRECTORIES",
];

/// What a call may set of Git's.
pub(super) fn callers_may_set(name: &str) -> bool {
    !name.starts_with("GIT_")
        || name.starts_with("GIT_AUTHOR_")
        || name.starts_with("GIT_COMMITTER_")
        || [
            "GIT_INDEX_FILE",
            "GIT_LITERAL_PATHSPECS",
            "GIT_NO_LAZY_FETCH",
        ]
        .contains(&name)
}

fn kept(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    !name.starts_with("GIT_") || KEPT.contains(&name.as_ref())
}

pub(super) fn make(env: Env<'_>, command: &mut Command) {
    match env {
        Env::Closed => {
            command.env_clear();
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
                ("GIT_OPTIONAL_LOCKS", "0"),
                ("GIT_ATTR_NOSYSTEM", "1"),
                ("GIT_ALLOW_PROTOCOL", ""),
            ] {
                command.env(key, value);
            }
        }
        Env::Operator => {
            for (name, _) in std::env::vars_os().filter(|(name, _)| !kept(name)) {
                command.env_remove(name);
            }
        }
        Env::Given(vars) => {
            command.env_clear();
            command.envs(
                vars.iter()
                    .filter(|(name, _)| kept(name))
                    .map(|(n, v)| (n, v)),
            );
        }
    }
    command.env("GIT_TERMINAL_PROMPT", "0");
    command.env("GIT_NO_LAZY_FETCH", "1");
    // What Git starts of its own is not found where a session can write.
    let search = match env {
        Env::Closed => return,
        Env::Operator => std::env::var_os("PATH"),
        Env::Given(vars) => (vars.iter().find(|(name, _)| name == "PATH")).map(|(_, v)| v.clone()),
    };
    if let Some(search) = search {
        let kept = std::env::split_paths(&search)
            .filter(|dir| dir.is_absolute() && !crate::git::host::open_to_session(dir));
        if let Ok(kept) = std::env::join_paths(kept) {
            command.env("PATH", kept);
        }
    }
}

/// What the closed environment adds before the settings every start has.
pub(super) fn closed_args(command: &mut Command) {
    command.args(["--no-replace-objects", "--literal-pathspecs"]);
    for setting in [
        "maintenance.auto=false",
        "gc.auto=0",
        "diff.external=",
        "protocol.allow=never",
        "core.attributesFile=/dev/null",
        "core.fsync=loose-object,reference",
        "core.fsyncMethod=fsync",
        "core.logAllRefUpdates=false",
    ] {
        command.args(["-c", setting]);
    }
}
