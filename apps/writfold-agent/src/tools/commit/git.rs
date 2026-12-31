//! Git as the host runs it for a commit (#853): as the operator, outside
//! the sandbox, with no hook, no file system monitor, no prompt, an
//! environment of its own and a bound on its time.
use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    io::Write as _,
    path::{Path, PathBuf},
    process::{Child, Stdio},
    time::{Duration, Instant},
};
use writfold_harness::claim::Claimed;
use writfold_runtime::git::start::{self, At, Does, Env, GitCommand};
use writfold_runtime::process::Watcher;

/// The longest one Git command may take.
pub const BOUND: Duration = Duration::from_secs(60);

/// How long a Git asked to end has to remove its locks before it is killed.
const GRACE: Duration = Duration::from_secs(5);

/// The variables Git, its identity, its signing, and its credential helpers need.
const PASSED: [&str; 20] = [
    "PATH",
    "HOME",
    "XDG_CONFIG_HOME",
    "XDG_RUNTIME_DIR",
    "GNUPGHOME",
    "GPG_AGENT_INFO",
    "SSH_AUTH_SOCK",
    "SSH_AGENT_PID",
    "GIT_ASKPASS",
    "GIT_SSH",
    "GIT_SSH_COMMAND",
    "GIT_SSH_VARIANT",
    "GIT_PROXY_COMMAND",
    "GIT_SSL_CAINFO",
    "GIT_SSL_CAPATH",
    "GIT_SSL_CERT",
    "GIT_SSL_KEY",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
    "GIT_CONFIG_NOSYSTEM",
];

/// The operator's part of this process's environment, and nothing of the
/// session's.
pub fn operator_env() -> Vec<(OsString, OsString)> {
    (PASSED.iter())
        .filter_map(|name| std::env::var_os(name).map(|value| (OsString::from(name), value)))
        .collect()
}

/// The Git the host runs: found once, as a full path no session can write,
/// with a `PATH` of the same kind.
pub struct Program {
    file: Result<PathBuf, String>,
    /// What Git and the programs it starts run with.
    env: Vec<(OsString, OsString)>,
    /// The `PATH` as the operator has it, for the check of what the
    /// configuration names: that check refuses more, never less.
    pub search: OsString,
}

/// Whether `path`, links followed, lies in one of `writable`. A path that
/// cannot be resolved counts: it can be made later.
fn open_to_writes(path: &Path, writable: &[PathBuf]) -> bool {
    std::fs::canonicalize(path).map_or(true, |real| writable.iter().any(|at| real.starts_with(at)))
}

impl Program {
    /// From the operator's environment `env`; `writable` are the places a
    /// session can write, each canonical. An entry of `PATH` that is empty,
    /// relative or in one of them is left out.
    pub fn found(env: Vec<(OsString, OsString)>, writable: &[PathBuf]) -> Self {
        let search = (env.iter())
            .find(|(name, _)| name == "PATH")
            .map_or_else(OsString::new, |(_, value)| value.clone());
        let dirs: Vec<PathBuf> = std::env::split_paths(&search)
            .filter(|dir| dir.is_absolute() && !open_to_writes(dir, writable))
            .collect();
        let kept = std::env::join_paths(&dirs).unwrap_or_default();
        let first = start::find(&kept, |_| false);
        let file = match first.map(std::fs::canonicalize) {
            Some(Ok(real)) if !open_to_writes(&real, writable) => Ok(real),
            Some(Ok(real)) => Err(format!(
                "the git on PATH is {}, which the session can write",
                real.display()
            )),
            Some(Err(why)) => Err(format!("git could not be found: {why}")),
            None => Err("no git in a folder of PATH that the session cannot write".to_owned()),
        };
        let env = (env.into_iter())
            .map(|(name, value)| match name == "PATH" {
                true => (name, kept.clone()),
                false => (name, value),
            })
            .collect();
        Self { file, env, search }
    }

    /// Git in `at`, each command held to `bound`.
    pub fn at<'a>(&'a self, at: &'a Path, bound: Duration) -> Git<'a> {
        Git {
            at,
            program: self,
            bound,
            off: BTreeSet::new(),
            index: None,
        }
    }
}

pub fn runnable(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(file)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

/// Git in one directory.
pub struct Git<'a> {
    pub at: &'a Path,
    pub program: &'a Program,
    bound: Duration,
    /// The hooks the configuration declares, each switched off by name.
    off: BTreeSet<String>,
    /// An index to use in place of the tree's own.
    index: Option<PathBuf>,
}

/// The hooks Git 2.54 and newer run from configuration, `hook.NAME.*`,
/// which `core.hooksPath` does not switch off.
pub fn configured_hooks<'a>(keys: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    (keys.into_iter())
        .filter_map(|key| {
            let (name, variable) = key.strip_prefix("hook.")?.rsplit_once('.')?;
            ["command", "event"]
                .contains(&variable)
                .then(|| name.to_owned())
        })
        .collect()
}

/// What one command said.
pub struct Said {
    pub ok: bool,
    /// The exit code, where it exited.
    pub code: Option<i32>,
    pub out: Vec<u8>,
    pub err: String,
}

impl Said {
    pub fn line(&self) -> String {
        String::from_utf8_lossy(&self.out).trim_end().to_owned()
    }

    /// The fields of a NUL-separated answer.
    pub fn fields(&self) -> Vec<String> {
        (self.out.split(|byte| *byte == 0))
            .filter(|field| !field.is_empty())
            .map(|field| String::from_utf8_lossy(field).into_owned())
            .collect()
    }
}

impl Git<'_> {
    /// `git SUBCOMMAND` here, for a call that does `does`: the pathspecs
    /// literal and no submodule looked into.
    fn command(&self, does: Does, subcommand: &str) -> Result<GitCommand, String> {
        let file = self.program.file.as_ref().map_err(String::clone)?;
        let env = Env::Given(&self.program.env);
        let at = At::Folder(self.at);
        let mut command = start::start(start::Git::Found(file), env, at, does, subcommand)?;
        command
            .env("GIT_LITERAL_PATHSPECS", "1")
            .setting("diff.ignoreSubmodules", "all");
        if let Some(index) = &self.index {
            command.env("GIT_INDEX_FILE", index);
        }
        Ok(command)
    }

    /// Use `index`, or the tree's own, for every command from here on.
    pub fn use_index(&mut self, index: Option<PathBuf>) {
        self.index = index;
    }

    /// Switch off, for every command from here on, the hooks the
    /// configuration declares. Listing the configuration runs none. The
    /// entries come back for a caller that reads them too.
    pub fn silence(&mut self) -> Result<Vec<String>, String> {
        let listed = self.run(&["config", "--list", "--show-origin", "-z"])?;
        if !listed.ok {
            return Err(format!(
                "the Git configuration cannot be read: {}",
                listed.err
            ));
        }
        let entries = listed.fields();
        self.off = configured_hooks((entries.iter().skip(1).step_by(2)).map(|entry| {
            entry
                .split_once('\n')
                .map_or(entry.as_str(), |(key, _)| key)
        }));
        Ok(entries)
    }

    /// The hooks switched off by [`Self::silence`].
    pub fn silenced(&self) -> impl Iterator<Item = &String> {
        self.off.iter()
    }

    /// Run `git ARGS`, a reading command only.
    pub fn run<S: AsRef<std::ffi::OsStr>>(&self, args: &[S]) -> Result<Said, String> {
        let words: Vec<_> = (args.iter())
            .map(|word| word.as_ref().to_string_lossy())
            .collect();
        if !reading(&words) {
            return Err(format!(
                "refused: git {} is not a reading command: it takes a claim: a bug of Writfold's",
                words.join(" ")
            ));
        }
        let (subcommand, rest) = split(args)?;
        let words: Vec<&str> = rest
            .iter()
            .filter_map(|one| one.as_ref().to_str())
            .collect();
        let does = Does::reading(subcommand, &words, crate::filters::programs());
        let mut command = self.command(does, subcommand)?;
        command.args(rest);
        bounded(command, "", self.bound)
    }

    /// A command that writes to the repository: it takes the claim.
    pub fn change<S: AsRef<std::ffi::OsStr>>(
        &self,
        claimed: &Claimed,
        args: &[S],
    ) -> Result<Said, String> {
        changes(claimed)?;
        self.written(&[], args, "")
    }

    /// As [`Self::change`], with settings of its own.
    pub fn change_with<S: AsRef<std::ffi::OsStr>>(
        &self,
        claimed: &Claimed,
        settings: &[(&str, &str)],
        args: &[S],
    ) -> Result<Said, String> {
        changes(claimed)?;
        self.written(settings, args, "")
    }

    /// As [`Self::change`], with `input` on standard input.
    pub fn fed<S: AsRef<std::ffi::OsStr>>(
        &self,
        claimed: &Claimed,
        args: &[S],
        input: &str,
    ) -> Result<Said, String> {
        changes(claimed)?;
        self.written(&[], args, input)
    }

    /// A read-only remote inspection (`remote`, `remote get-url`, `ls-remote`)
    /// under `Does::Push` (#858).
    pub fn push_read<S: AsRef<std::ffi::OsStr>>(&self, args: &[S]) -> Result<Said, String> {
        let (subcommand, rest) = split(args)?;
        if !matches!(subcommand, "remote" | "ls-remote") {
            return Err(format!(
                "refused: git {subcommand} is not a push-read command"
            ));
        }
        let mut command = self.command(Does::Push, subcommand)?;
        command.args(rest);
        bounded(command, "", self.bound)
    }

    /// Push one local branch to one remote under `Does::Push` (#858): requires
    /// a `Push` or `Publish` claim, never forced, hooks off.
    pub fn push_send<S: AsRef<std::ffi::OsStr>>(
        &self,
        claimed: &Claimed,
        args: &[S],
    ) -> Result<Said, String> {
        pushes(claimed)?;
        let (subcommand, rest) = split(args)?;
        if subcommand != "push" {
            return Err(format!("refused: git {subcommand} is not push"));
        }
        let mut command = self.command(Does::Push, subcommand)?;
        command.args(rest);
        bounded(command, "", self.bound)
    }

    fn written<S: AsRef<std::ffi::OsStr>>(
        &self,
        settings: &[(&str, &str)],
        args: &[S],
        input: &str,
    ) -> Result<Said, String> {
        let (subcommand, rest) = split(args)?;
        let mut command = self.command(Does::Writes(crate::filters::programs()), subcommand)?;
        for (key, value) in settings {
            command.setting(key, value);
        }
        command.args(rest);
        bounded(command, input, self.bound)
    }

    /// Where Git would look for hooks, as the operator's configuration has
    /// it. It runs nothing.
    pub fn hooks_dir(&self) -> Result<PathBuf, String> {
        let file = self.program.file.as_ref().map_err(String::clone)?;
        let env = Env::Given(&self.program.env);
        let at = At::Folder(self.at);
        let command = start::hooks_dir(start::Git::Found(file), env, at)?;
        let said = bounded(command, "", self.bound)?;
        Ok(self.at.join(said.line()))
    }
}

fn split<S: AsRef<std::ffi::OsStr>>(args: &[S]) -> Result<(&str, &[S]), String> {
    let (subcommand, rest) = args.split_first().ok_or("no Git command")?;
    let subcommand = subcommand.as_ref().to_str().ok_or("no Git command")?;
    Ok((subcommand, rest))
}

/// What may run with no claim: the verbs that read, in the forms this tool
/// uses them.
fn reading<S: AsRef<str>>(args: &[S]) -> bool {
    let has = |flag: &str| args.iter().any(|word| word.as_ref() == flag);
    // `diff` and `log` write a file with `--output`, which Git also takes
    // shortened.
    let writes = |word: &S| {
        let name = word.as_ref().split('=').next().unwrap_or_default();
        name.len() >= 5 && "--output".starts_with(name)
    };
    if args.iter().any(writes) {
        return false;
    }
    match args.first().map(AsRef::as_ref) {
        Some(
            "cat-file" | "check-ref-format" | "diff" | "diff-tree" | "log" | "ls-files"
            | "merge-base" | "rev-parse" | "show-ref",
        ) => true,
        Some("status") => has("--porcelain"),
        Some("worktree") => args.get(1).is_some_and(|w| w.as_ref() == "list"),
        Some("config") => has("--list") || has("--get"),
        // With one ref it reads; with two it moves the first.
        Some("symbolic-ref") => has("--short") && args.len() == 4,
        _ => false,
    }
}

/// A commit, or the writing of a new folder.
fn changes(claimed: &Claimed) -> Result<(), String> {
    use writfold_harness::wants::Act;
    claimed.of(Act::Commit).or_else(|_| claimed.of(Act::Write))
}

/// A push or publish claim (#858).
fn pushes(claimed: &Claimed) -> Result<(), String> {
    use writfold_harness::wants::Act;
    claimed.of(Act::Push).or_else(|_| claimed.of(Act::Publish))
}

fn drained(
    scope: &crate::runtime::Scope,
    from: Option<impl std::io::Read + Send + 'static>,
) -> tokio::sync::oneshot::Receiver<Vec<u8>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    scope.spawn_blocking(move || {
        let mut all = Vec::new();
        if let Some(mut from) = from {
            // What could be read before a fault is what there is to show.
            let _partial = from.read_to_end(&mut all);
        }
        let _ = tx.send(all);
    });
    rx
}

/// Whether the group's leader has ended, without reaping it: its number is
/// still its own.
fn ended(group: Pid) -> std::io::Result<bool> {
    let flags = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    Ok(waitid(WaitId::Pid(group), flags)?.is_some())
}

/// End a Git that ran too long, with every process of its group: asked
/// first, so it removes its lock files, then killed. The leader is not
/// reaped before the group is signalled and its watcher gone.
fn stop(child: &mut Child, watched: Option<Watcher>) -> std::io::Result<()> {
    if let Some(group) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
        writfold_runtime::process::end_group(group, GRACE);
    }
    drop(watched);
    child.wait().map(|_| ())
}

fn bounded(mut command: GitCommand, input: &str, bound: Duration) -> Result<Said, String> {
    let failed = |why: std::io::Error| format!("git could not be run: {why}");
    command
        .own_group()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    // Hooks and filters run in Git's group: they go with a session that is
    // killed (#1546). With no watcher Git does not run.
    let group = (i32::try_from(child.id()).ok().and_then(Pid::from_raw))
        .ok_or("git could not be run: it has no process group")?;
    let watched = match Watcher::over(group) {
        Ok(watched) => watched,
        Err(why) => {
            stop(&mut child, None).map_err(failed)?;
            return Err(format!(
                "git was stopped as it started: its watcher could not be started: {why}"
            ));
        }
    };
    let scope = crate::runtime::Scope::new();
    let out = drained(&scope, child.stdout.take());
    let err = drained(&scope, child.stderr.take());
    let join_both = |out: tokio::sync::oneshot::Receiver<Vec<u8>>,
                     err: tokio::sync::oneshot::Receiver<Vec<u8>>| {
        scope.join_all();
        (
            out.blocking_recv().unwrap_or_default(),
            err.blocking_recv().unwrap_or_default(),
        )
    };
    let waited: Result<(), String> = (|| {
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(input.as_bytes()).map_err(failed)?;
        }
        let began = Instant::now();
        while !ended(group).map_err(failed)? {
            if began.elapsed() > bound {
                return Err(format!("git ran for {} s and was stopped", bound.as_secs()));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    })();
    if let Err(why) = waited {
        let stopped = stop(&mut child, Some(watched)).map_err(failed);
        drop(join_both(out, err));
        stopped?;
        return Err(why);
    }
    // What Git started may still hold its pipes: the watcher stays over the
    // group until they close, and goes before Git is reaped.
    let (out, err) = join_both(out, err);
    drop(watched);
    let status = child.wait().map_err(failed)?;
    Ok(Said {
        ok: status.success(),
        code: status.code(),
        out,
        err: String::from_utf8_lossy(&err).trim().to_owned(),
    })
}

#[cfg(test)]
mod tests;
