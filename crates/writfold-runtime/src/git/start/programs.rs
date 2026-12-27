//! The programs a configuration names, before a call that reads or writes
//! the work tree: filters switched off or checked, declared hooks off.
use super::{At, Env, Git, GitCommand, Programs, Refused, base};
use crate::git::host::{configured, own_files, wants_safe_path};
use crate::git::reads;
use crate::process::{self, ProcessError, ProcessLimits};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// The longest the configuration is waited for.
const WITHIN: Duration = Duration::from_secs(5);
const MOST: u64 = 1 << 20;

/// Whether the repository's own configuration files can name a filter or a
/// hook. In the closed environment no other file is read, so where none of
/// these words stands there is nothing to list, and no process is started.
pub fn may_name(git_dir: &Path) -> bool {
    let shared = std::fs::read_to_string(git_dir.join("commondir"))
        .map_or_else(|_| git_dir.to_owned(), |named| git_dir.join(named.trim()));
    [shared.join("config"), git_dir.join("config.worktree")]
        .iter()
        .any(|file| match std::fs::read(file) {
            Ok(bytes) => {
                let text = bytes.to_ascii_lowercase();
                ["filter", "hook", "include"]
                    .iter()
                    .any(|word| text.windows(word.len()).any(|at| at == word.as_bytes()))
            }
            Err(why) => why.kind() != std::io::ErrorKind::NotFound,
        })
}

/// The configuration as `config --list --show-origin -z` gives it.
fn listed(
    git: Git<'_>,
    env: Env<'_>,
    (at, by): (At<'_>, Option<Instant>),
) -> Result<Vec<String>, Refused> {
    let mut ask: GitCommand = base(git, env, at, true)?;
    "config".clone_into(&mut ask.subcommand);
    ask.args(["--list", "--show-origin", "-z"]);
    let unread = |why: String| Refused::Program(format!("its configuration cannot be read: {why}"));
    let out = match git {
        Git::Admitted(executable) => {
            let deadline = Instant::now()
                .checked_add(WITHIN)
                .ok_or_else(|| unread("no deadline".to_owned()))?;
            // No longer than the call it is for, nor past the thread's
            // instant for its reads of Git.
            let deadline = reads::by(by.map_or(deadline, |by| by.min(deadline)));
            let bytes =
                |n| writfold_domain::ByteCount::new(n).map_err(|why| unread(why.to_string()));
            process::run(
                ask.native()?,
                &[],
                ProcessLimits::new(bytes(MOST)?, bytes(MOST)?),
                deadline,
                &AtomicBool::new(false),
                executable.supervisor(),
            )
            .map_err(|why| match why {
                ProcessError::Deadline => Refused::Late,
                why => unread(why.to_string()),
            })?
            .stdout
        }
        Git::Found(_) => {
            let done = ask.output()?;
            if !done.status.success() {
                return Err(unread(
                    String::from_utf8_lossy(&done.stderr).trim().to_owned(),
                ));
            }
            done.stdout
        }
    };
    Ok((out.split(|byte| *byte == 0))
        .filter(|field| !field.is_empty())
        .map(|field| String::from_utf8_lossy(field).into_owned())
        .collect())
}

/// The settings that switch off what `keys` declare: every hook declared by
/// name (Git 2.54 runs those whatever `core.hooksPath` says) and, when
/// `filters`, every filter.
fn switches<'a>(keys: impl Iterator<Item = &'a str>, filters: bool) -> Vec<(String, &'static str)> {
    let mut off = std::collections::BTreeMap::new();
    for key in keys {
        let Some((section, variable)) = key.rsplit_once('.') else {
            continue;
        };
        if section.starts_with("hook.") && ["command", "event"].contains(&variable) {
            off.insert(format!("{section}.enabled"), "false");
        }
        if filters && section.starts_with("filter.") {
            for name in ["clean", "smudge", "process"] {
                off.insert(format!("{section}.{name}"), "");
            }
            // A required filter that does nothing fails the whole call.
            off.insert(format!("{section}.required"), "false");
        }
    }
    off.into_iter().collect()
}

/// The top of the work tree a call at `at` reads.
fn top(at: At<'_>) -> Option<PathBuf> {
    match at {
        At::Folder(dir) => (dir.ancestors())
            .find(|folder| folder.join(".git").exists())
            .map(Path::to_owned),
        At::Tree { top, .. } => Some(top.to_owned()),
        // A linked worktree is made from the repository alone: its filters
        // are judged against the tree the repository lies in.
        At::Repository { git_dir, work_tree } => work_tree.map(Path::to_owned).or_else(|| {
            let named = git_dir.file_name().is_some_and(|name| name == ".git");
            named
                .then(|| git_dir.parent().map(Path::to_owned))
                .flatten()
        }),
    }
}

pub(super) fn deal(
    git: Git<'_>,
    env: Env<'_>,
    (at, by): (At<'_>, Option<Instant>),
    programs: Programs,
    command: &mut Command,
) -> Result<(), Refused> {
    if let (Env::Closed, At::Repository { git_dir, .. }) = (env, at)
        && !may_name(git_dir)
    {
        return Ok(());
    }
    let fields = listed(git, env, (at, by))?;
    // A file of the tree configures nothing, whatever the call runs.
    if programs == Programs::Off
        && let Some(top) = top(at)
    {
        own_files(&top, &fields).map_err(Refused::Program)?;
    }
    let after_sandbox = programs == Programs::CheckedAfterSandbox;
    if (after_sandbox || programs == Programs::Checked)
        && let Some(top) = top(at)
    {
        let search = match env {
            Env::Closed => std::ffi::OsString::new(),
            Env::Operator => std::env::var_os("PATH").unwrap_or_default(),
            Env::Given(vars) => (vars.iter().find(|(name, _)| name == "PATH"))
                .map_or_else(Default::default, |(_, value)| value.clone()),
        };
        configured(&top, &fields, &search, after_sandbox).map_err(Refused::Program)?;
    }
    // In open your configuration runs unchanged.
    if (after_sandbox || programs == Programs::Checked) && wants_safe_path(&fields) {
        command.env("PYTHONSAFEPATH", "1");
    }
    let keys = (fields.iter().skip(1).step_by(2)).map(|entry| {
        entry
            .split_once('\n')
            .map_or(entry.as_str(), |(key, _)| key)
    });
    let off = switches(keys, programs == Programs::Off);
    // Given this way they are read last, so they hold over a file's, and a
    // name may hold any character.
    command.env("GIT_CONFIG_COUNT", off.len().to_string());
    for (number, (key, value)) in off.iter().enumerate() {
        command
            .env(format!("GIT_CONFIG_KEY_{number}"), key)
            .env(format!("GIT_CONFIG_VALUE_{number}"), value);
    }
    Ok(())
}
