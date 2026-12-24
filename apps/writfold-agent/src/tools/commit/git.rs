//! Git as the host runs it for a commit (#853): as the operator, outside
//! the sandbox, with no hook, no file system monitor, no prompt, an
//! environment of its own and a bound on its time.
use std::{
    ffi::OsString,
    io::Write as _,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// The longest one Git command may take.
const BOUND: Duration = Duration::from_secs(60);

/// The variables Git, its identity and its signing need.
const PASSED: [&str; 8] = [
    "PATH",
    "HOME",
    "XDG_CONFIG_HOME",
    "XDG_RUNTIME_DIR",
    "GNUPGHOME",
    "GPG_AGENT_INFO",
    "SSH_AUTH_SOCK",
    "SSH_AGENT_PID",
];

/// The operator's part of this process's environment, and nothing of the
/// session's.
pub fn operator_env() -> Vec<(OsString, OsString)> {
    (PASSED.iter())
        .filter_map(|name| std::env::var_os(name).map(|value| (OsString::from(name), value)))
        .collect()
}

/// Git in one directory.
pub struct Git<'a> {
    pub at: &'a Path,
    pub env: &'a [(OsString, OsString)],
}

/// What one command said.
pub struct Said {
    pub ok: bool,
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
    fn command(&self) -> Command {
        let mut command = Command::new("git");
        command.arg("-C").arg(self.at).env_clear();
        command.envs(self.env.iter().map(|(name, value)| (name, value)));
        command
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_LITERAL_PATHSPECS", "1");
        command
    }

    /// Run `git ARGS` with hooks and the file system monitor off.
    pub fn run<S: AsRef<std::ffi::OsStr>>(&self, args: &[S]) -> Result<Said, String> {
        self.fed(args, "")
    }

    /// As [`Self::run`], with `input` on standard input.
    pub fn fed<S: AsRef<std::ffi::OsStr>>(&self, args: &[S], input: &str) -> Result<Said, String> {
        let mut command = self.command();
        command.args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "diff.ignoreSubmodules=all",
        ]);
        command.args(args);
        bounded(command, input)
    }

    /// Where Git would look for hooks, as the operator's configuration has
    /// it: the one command run without the override above. It runs nothing.
    pub fn hooks_dir(&self) -> Result<PathBuf, String> {
        let mut command = self.command();
        command.args(["rev-parse", "--git-path", "hooks"]);
        let said = bounded(command, "")?;
        Ok(self.at.join(said.line()))
    }
}

fn drained(from: Option<impl std::io::Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut all = Vec::new();
        if let Some(mut from) = from {
            // What could be read before a fault is what there is to show.
            let _partial = from.read_to_end(&mut all);
        }
        all
    })
}

fn bounded(mut command: Command, input: &str) -> Result<Said, String> {
    let failed = |why: std::io::Error| format!("git could not be run: {why}");
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(failed)?;
    let out = drained(child.stdout.take());
    let err = drained(child.stderr.take());
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes()).map_err(failed)?;
    }
    let began = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(failed)? {
            break status;
        }
        if began.elapsed() > BOUND {
            child.kill().map_err(failed)?;
            child.wait().map_err(failed)?;
            return Err(format!("git ran for {} s and was stopped", BOUND.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let joined = |thread: std::thread::JoinHandle<Vec<u8>>| thread.join().unwrap_or_default();
    Ok(Said {
        ok: status.success(),
        out: joined(out),
        err: String::from_utf8_lossy(&joined(err)).trim().to_owned(),
    })
}
