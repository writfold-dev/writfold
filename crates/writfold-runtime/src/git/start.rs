//! The one place a Git is started (#1440). Every Git call Writfold makes on
//! a repository, from the KB, the runtime and the harness, is built here:
//! the repository is judged, the environment is made, the settings every
//! start passes are passed, and the subcommand is held to what its caller
//! says it does. A caller gets a [`GitCommand`], to which it can add the
//! subcommand's arguments and a short list of settings and variables, and
//! nothing that Git reads before its subcommand. The boundary check refuses
//! a Git started anywhere else.
mod environment;
mod programs;
mod search;
mod submodules;
mod table;
#[cfg(test)]
mod tests;

pub use environment::{Env, KEPT};
pub use programs::may_name;
pub use table::{Does, Programs};

use super::{GitError, GitExecutable};
use crate::process::ProcessError;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use thiserror::Error;

static BUILT: AtomicU64 = AtomicU64::new(0);

/// How many Git commands this process has built with an admitted
/// executable, for a test that holds a verb to its number of processes.
pub fn commands_built() -> u64 {
    BUILT.load(Ordering::Relaxed)
}

/// Why a Git was not started.
#[derive(Debug, Error)]
pub enum Refused {
    /// The repository is one Git is not run in, or there is none.
    #[error("{0}")]
    Repository(String),
    /// The configuration names a program that would run.
    #[error("Writfold runs no Git here: {0}")]
    Program(String),
    /// The call asks for more than it said it does. A fault of Writfold's.
    #[error("Writfold does not run this Git command: {0}")]
    Call(String),
    /// An `add` named a submodule.
    #[error("{0:?} is a submodule, which Writfold does not add; next: add it with your own git")]
    Submodule(String),
    #[error("git could not be run: {0}")]
    Io(#[from] io::Error),
    /// The configuration listing before the call ran out of its time.
    #[error("Git did not answer in time")]
    Late,
}

/// Which Git is started. Never a bare name: what a `PATH` holds is looked
/// up once, by [`find`].
#[derive(Clone, Copy, Debug)]
pub enum Git<'a> {
    /// The pinned executable a process admitted.
    Admitted(&'a GitExecutable<'a>),
    /// A full path.
    Found(&'a Path),
}

/// Where it runs.
#[derive(Clone, Copy, Debug)]
pub enum At<'a> {
    /// The repository Git finds from this folder.
    Folder(&'a Path),
    /// The same, with the top of the work tree named outright.
    Tree { dir: &'a Path, top: &'a Path },
    /// This Git directory and no other.
    Repository {
        git_dir: &'a Path,
        work_tree: Option<&'a Path>,
    },
}

/// The settings a caller may add, in lower case. Everything else a Git
/// reads from `-c` is this module's or the operator's.
const SETTINGS: [&str; 8] = [
    "checkout.workers",
    "commit.gpgsign",
    "core.excludesfile",
    "core.ignorecase",
    "core.logallrefupdates",
    "core.quotepath",
    "user.email",
    "user.name",
];

/// A Git command on its way. It holds no way back to the bare command.
#[derive(Debug)]
pub struct GitCommand {
    command: Command,
    does: Does,
    subcommand: String,
    /// What stands after the subcommand.
    rest: Vec<OsString>,
    /// Settings, which Git reads before its subcommand.
    settings: Vec<OsString>,
    refused: Option<String>,
    /// Whether the environment starts from none.
    cleared: bool,
    /// The submodules and repositories an `add` left out.
    left_out: Vec<String>,
    /// What an `add` of the whole tree started from, until it has run.
    before: Option<submodules::Before>,
}

/// `search` as a program is looked up in it for Git's starts: the folders by
/// their real places, without those a session can write.
pub fn closed_path(search: &OsStr) -> OsString {
    search::closed_to_sessions(search)
}

/// The first `git` in `search` that can be run, from a full folder that
/// `skip` does not name.
pub fn find(search: &OsStr, skip: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    std::env::split_paths(search)
        .filter(|dir| dir.is_absolute() && !skip(dir))
        .map(|dir| dir.join("git"))
        .find(|file| {
            std::fs::metadata(file)
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
}

/// The Git the host runs where it pins none: from this process's `PATH`,
/// never from a folder a session can write.
pub fn host_git() -> Result<PathBuf, Refused> {
    let search = std::env::var_os("PATH").unwrap_or_default();
    find(&search::closed_to_sessions(&search), |_| false)
        .ok_or_else(|| Refused::Repository("no git in a folder of PATH".to_owned()))
}

/// `git SUBCOMMAND` at `at`, for a call that `does` what it says.
pub fn start(
    git: Git<'_>,
    env: Env<'_>,
    at: At<'_>,
    does: Does,
    subcommand: &str,
) -> Result<GitCommand, Refused> {
    start_within(git, env, (at, None), does, subcommand)
}

/// [`start`] for a call that has until `by`: the configuration listed
/// before it has no longer than that either (#1550).
pub(super) fn start_by(
    git: Git<'_>,
    env: Env<'_>,
    (at, by): (At<'_>, Instant),
    does: Does,
    subcommand: &str,
) -> Result<GitCommand, Refused> {
    start_within(git, env, (at, Some(by)), does, subcommand)
}

fn start_within(
    git: Git<'_>,
    env: Env<'_>,
    (at, by): (At<'_>, Option<Instant>),
    does: Does,
    subcommand: &str,
) -> Result<GitCommand, Refused> {
    table::allowed(does, subcommand)?;
    let mut built = base(git, env, at, true)?;
    if let Some(programs) = does.programs() {
        programs::deal(git, env, (at, by), programs, &mut built.command)?;
    }
    if !matches!(
        does,
        Does::Writes(_) | Does::Refresh(_) | Does::Sync | Does::Push
    ) {
        built.command.env("GIT_OPTIONAL_LOCKS", "0");
    }
    if does == Does::Sync {
        built.command.env("GIT_EDITOR", "true");
        built.command.env("GIT_SEQUENCE_EDITOR", "true");
    }
    built.does = does;
    subcommand.clone_into(&mut built.subcommand);
    // No Git start of Writfold's looks into a submodule.
    let apart: &[&str] = match subcommand {
        "status" | "diff" => &["--ignore-submodules=dirty"],
        "checkout" | "switch" => &["-q"],
        "commit" => &["--allow-empty"],
        _ => &[],
    };
    built.rest.extend(apart.iter().map(OsString::from));
    // A diff shows what is in the files, through no program of anyone's.
    if matches!(subcommand, "diff" | "log") {
        built
            .rest
            .extend(["--no-ext-diff", "--no-textconv"].map(OsString::from));
    }
    Ok(built)
}

/// Where Git would look for hooks, as the configuration has it: the one
/// command without the `core.hooksPath` that every other start passes. It
/// runs nothing.
pub fn hooks_dir(git: Git<'_>, env: Env<'_>, at: At<'_>) -> Result<GitCommand, Refused> {
    let mut built = base(git, env, at, false)?;
    "rev-parse".clone_into(&mut built.subcommand);
    built
        .rest
        .extend(["--git-path", "hooks"].map(OsString::from));
    Ok(built)
}

/// [`start`] as the operator, with the host's own Git, in the repository
/// found from `dir`.
pub fn operator(dir: &Path, does: Does, subcommand: &str) -> Result<GitCommand, Refused> {
    let program = host_git()?;
    let git = Git::Found(&program);
    start(git, Env::Operator, At::Folder(dir), does, subcommand)
}

/// `git init -q DIR`: there is no repository yet to judge, and the operator
/// asked for one by name.
pub fn init(git: &Path, dir: &Path) -> GitCommand {
    let mut command = Command::new(git);
    environment::make(Env::Operator, &mut command);
    command.args(["-c", "core.hooksPath=/dev/null"]);
    GitCommand {
        command,
        does: Does::Reads,
        subcommand: "init".to_owned(),
        rest: vec!["-q".into(), dir.into()],
        settings: Vec::new(),
        refused: None,
        cleared: false,
        left_out: Vec::new(),
        before: None,
    }
}

/// The command up to its subcommand.
fn base(git: Git<'_>, env: Env<'_>, at: At<'_>, no_hooks: bool) -> Result<GitCommand, Refused> {
    let mut command = match git {
        Git::Admitted(executable) => {
            BUILT.fetch_add(1, Ordering::Relaxed);
            let path = executable
                .path()
                .map_err(|why| Refused::Repository(why.to_string()))?;
            Command::new(path)
        }
        Git::Found(path) if path.is_absolute() => Command::new(path),
        Git::Found(path) => {
            return Err(Refused::Call(format!(
                "{} is not a full path",
                path.display()
            )));
        }
    };
    environment::make(env, &mut command);
    match at {
        At::Folder(dir) => super::host::aim(&mut command, dir).map_err(Refused::Repository)?,
        At::Tree { dir, top } => {
            super::host::aim(&mut command, dir).map_err(Refused::Repository)?;
            command.arg("--work-tree").arg(top);
        }
        At::Repository { git_dir, work_tree } => {
            super::command::allowed(git_dir, work_tree)
                .map_err(|why| Refused::Repository(why.to_string()))?;
            command.current_dir(work_tree.unwrap_or(git_dir));
            command.arg("--git-dir").arg(git_dir);
            if let Some(tree) = work_tree {
                command.arg("--work-tree").arg(tree);
            }
        }
    }
    if matches!(env, Env::Closed) {
        environment::closed_args(&mut command);
    }
    command.arg("--no-pager");
    for setting in [
        "submodule.recurse=false",
        "status.submoduleSummary=false",
        "diff.submodule=short",
        "core.fsmonitor=false",
        "core.pager=cat",
        // No Git start of Writfold's looks into a submodule.
        "diff.ignoreSubmodules=dirty",
    ] {
        command.args(["-c", setting]);
    }
    if no_hooks {
        command.args(["-c", "core.hooksPath=/dev/null"]);
    }
    Ok(GitCommand {
        command,
        does: Does::Reads,
        subcommand: String::new(),
        rest: Vec::new(),
        settings: Vec::new(),
        refused: None,
        cleared: !matches!(env, Env::Operator),
        left_out: Vec::new(),
        before: None,
    })
}

impl GitCommand {
    /// Arguments of the subcommand. They stand after it, so Git reads none
    /// of them as an option of its own (`-c`, `--git-dir`, `--work-tree`,
    /// `--exec-path`).
    pub fn args<S: AsRef<OsStr>>(&mut self, args: impl IntoIterator<Item = S>) -> &mut Self {
        (self.rest).extend(args.into_iter().map(|one| one.as_ref().to_owned()));
        self
    }

    pub fn arg(&mut self, arg: impl AsRef<OsStr>) -> &mut Self {
        self.args([arg])
    }

    /// `-c KEY=VALUE`, for one of [`SETTINGS`].
    pub fn setting(&mut self, key: &str, value: &str) -> &mut Self {
        let key_is = key.to_ascii_lowercase();
        // Submodules may be left alone more than every start leaves them.
        let stricter = key_is == "diff.ignoresubmodules" && value == "all";
        // A work tree of Writfold's own may be checked out whole, whatever
        // sparse checkout the tree it was made from has.
        let whole = key_is == "core.sparsecheckout" && value == "false";
        if stricter || whole || SETTINGS.contains(&key_is.as_str()) {
            self.settings.push(format!("{key}={value}").into());
        } else {
            self.refused = Some(format!("a caller may not set {key}"));
        }
        self
    }

    /// A variable of the call's own. Of Git's, only the few that name a
    /// call's index, its pathspecs or a commit's people.
    pub fn env(&mut self, name: &str, value: impl AsRef<OsStr>) -> &mut Self {
        if environment::callers_may_set(name) {
            self.command.env(name, value);
        } else {
            self.refused = Some(format!("a caller may not set {name}"));
        }
        self
    }

    pub fn stdin(&mut self, from: impl Into<Stdio>) -> &mut Self {
        self.command.stdin(from);
        self
    }

    pub fn stdout(&mut self, to: impl Into<Stdio>) -> &mut Self {
        self.command.stdout(to);
        self
    }

    pub fn stderr(&mut self, to: impl Into<Stdio>) -> &mut Self {
        self.command.stderr(to);
        self
    }

    /// A process group of its own, so it can be ended with what it starts.
    pub fn own_group(&mut self) -> &mut Self {
        self.command.process_group(0);
        self
    }

    /// The command, whole, once what was asked of it is what it may do.
    pub(crate) fn native(&mut self) -> Result<&mut Command, Refused> {
        if let Some(why) = &self.refused {
            return Err(Refused::Call(why.clone()));
        }
        table::arguments(self.does, &self.subcommand, &self.rest)?;
        if self.subcommand == "add" {
            submodules::keep_out(self)?;
        }
        let before: Vec<OsString> = (self.settings.drain(..))
            .flat_map(|one| [OsString::from("-c"), one])
            .collect();
        let subcommand = std::mem::take(&mut self.subcommand);
        if !subcommand.is_empty() {
            self.command
                .args(before)
                .arg(subcommand)
                .args(self.rest.drain(..));
        }
        Ok(&mut self.command)
    }

    /// What an `add` of the whole tree did not record.
    pub fn left_out(&self) -> &[String] {
        &self.left_out
    }

    pub fn output(&mut self) -> Result<Output, Refused> {
        let out = self.native()?.output()?;
        if out.status.success() {
            submodules::take_back(self)?;
        }
        Ok(out)
    }

    pub fn spawn(&mut self) -> Result<Child, Refused> {
        Ok(self.native()?.spawn()?)
    }
}

impl From<Refused> for GitError {
    fn from(why: Refused) -> Self {
        match why {
            // The same error as a read that ran out of time.
            Refused::Late => Self::Process(ProcessError::Deadline),
            why => Self::Refused(why.to_string()),
        }
    }
}

impl From<Refused> for String {
    fn from(why: Refused) -> Self {
        why.to_string()
    }
}
