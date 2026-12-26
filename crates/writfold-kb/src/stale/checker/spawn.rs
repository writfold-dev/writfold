//! Finding and running one checker. A checker named `<name>` is the
//! executable `writfold-check-<name>` on `PATH`, found the way
//! Git's programs are found; the KB holds no command line and no secret.
//! Finding it stats `PATH` only. Running it is one supervised process group per exchange:
//! the requests are written to stdin, which is then closed, and the replies
//! are read from stdout until it exits or the deadline passes (TERM, a
//! grace period, then KILL), so nothing it started outlives it.
use super::held::Boxed;
use std::ffi::OsStr;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use writfold_runtime::git::start::closed_path;
use writfold_runtime::process::{TailLimits, TailedEnd, run_tailed_input};

/// The executable's name for a checker name.
pub fn program(name: &str) -> String {
    format!("writfold-check-{name}")
}

/// The first executable `writfold-check-<name>` on `PATH`, found the way
/// Git's programs are found.
pub fn find(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    find_in(&closed_path(&path), name)
}

/// The folder of `PATH` that holds a checker [`find`] leaves out, which it
/// does where the folder is one a session can write.
pub fn left_out(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    match find(name) {
        Some(_) => None,
        None => find_in(&path, name).and_then(|file| file.parent().map(Path::to_owned)),
    }
}

/// Why a checker that [`find`] does not give is not there.
pub fn missing(name: &str) -> String {
    said(name, left_out(name).as_deref())
}

fn said(name: &str, left_out: Option<&Path>) -> String {
    let program = program(name);
    match left_out {
        Some(dir) => format!(
            "{program} was left out: its folder {} is one a session can write",
            dir.display()
        ),
        None => format!("{program} is not on PATH"),
    }
}

fn find_in(search: &OsStr, name: &str) -> Option<PathBuf> {
    std::env::split_paths(search)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(program(name)))
        .find(|file| {
            std::fs::metadata(file)
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// Default deadline of one exchange, in seconds.
pub const TIMEOUT: u64 = 60;
/// Between TERM and KILL at the deadline.
const GRACE: Duration = Duration::from_secs(2);
/// Reply bytes accepted from one exchange.
const LIMIT: usize = 16 << 20;

/// The exchange's deadline: `WRITFOLD_CHECKER_TIMEOUT` seconds (1 to 3600),
/// else [`TIMEOUT`].
pub fn timeout() -> u64 {
    std::env::var("WRITFOLD_CHECKER_TIMEOUT")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|n| (1..=3600).contains(n))
        .unwrap_or(TIMEOUT)
}

/// Default bound for all the checking of one `kb stale`, in exchange
/// deadlines: twice [`timeout`].
const TOTAL_FACTOR: u64 = 2;
/// Checker processes running at once, at most; also the repositories read
/// at once, so a run has at most twice this many process groups.
pub const AT_ONCE: usize = 4;

/// The bound for the whole of the checking:
/// `WRITFOLD_CHECKER_TOTAL_TIMEOUT` seconds (1 to 7200), else twice the
/// deadline of one exchange.
pub fn total_timeout() -> u64 {
    std::env::var("WRITFOLD_CHECKER_TOTAL_TIMEOUT")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|n| (1..=7200).contains(n))
        .unwrap_or_else(|| timeout().saturating_mul(TOTAL_FACTOR))
}

/// How many checkers, and how many repositories, `kb stale` works on at
/// once: `WRITFOLD_STALE_JOBS` (1 to [`AT_ONCE`]), else [`AT_ONCE`]. With 1
/// it runs one process at a time.
pub fn at_once() -> usize {
    std::env::var("WRITFOLD_STALE_JOBS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|n| (1..=AT_ONCE).contains(n))
        .unwrap_or(AT_ONCE)
}

/// How long one exchange may take, and what to say when it takes longer.
#[derive(Clone, Debug)]
pub struct Deadline {
    pub limit: Duration,
    pub said: String,
}

impl Deadline {
    /// The deadline of one exchange on its own: [`timeout`].
    pub fn own() -> Self {
        let seconds = timeout();
        Self {
            limit: Duration::from_secs(seconds),
            said: format!("timed out after {seconds} s"),
        }
    }
}

/// What one exchange produced: its reply lines, and why the run itself
/// failed (a timeout, a non-zero exit, a signal, too much output), if it
/// did.
#[derive(Clone, Debug, Default)]
pub struct Ran {
    pub lines: Vec<String>,
    pub failed: Option<String>,
    /// The failure is that the deadline passed.
    pub timed_out: bool,
}

/// The requests of one exchange as a file, in a folder of its own that is
/// removed with it: the sandbox gives a command the null device for input.
struct Input(PathBuf);

impl Input {
    fn new(text: &str) -> std::io::Result<Input> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("writfold-check-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::DirBuilder::new().mode(0o700).create(&folder)?;
        let input = Input(std::fs::canonicalize(&folder)?);
        std::fs::write(input.file(), text)?;
        Ok(input)
    }

    fn file(&self) -> PathBuf {
        self.0.join("requests")
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// `program` in the sandbox: the KB read-only, the session's tool roots, the
/// program itself and its requests bound, and the network only as `boxed`
/// says.
fn sandboxed(
    program: &Path,
    dir: &Path,
    boxed: &Boxed,
    requests: &Path,
) -> std::io::Result<Command> {
    let program = std::fs::canonicalize(program)?;
    let kb = std::fs::canonicalize(&boxed.kb)?;
    let dir = std::fs::canonicalize(dir)?;
    let mut tools = boxed.tools.clone();
    tools.bind.extend([program.clone(), requests.to_owned()]);
    Ok(writfold_runtime::git::host::sandboxed(
        &writfold_runtime::contain::Spec {
            tree: &kb,
            kb: &kb,
            write: false,
            network: boxed.network,
            more: &Default::default(),
            outputs: &[],
            tools: &tools,
            cwd: &dir,
            env: &[],
            argv: &[
                "/bin/sh".to_owned(),
                "-c".to_owned(),
                "exec \"$1\" < \"$2\"".to_owned(),
                "sh".to_owned(),
                program.display().to_string(),
                requests.display().to_string(),
            ],
        },
    ))
}

/// Run `program` in `dir` with `input` on stdin, in the sandbox when `boxed`.
pub(super) fn run(
    program: &Path,
    (dir, boxed): (&Path, Option<&Boxed>),
    input: &str,
    deadline: &Deadline,
) -> Ran {
    let failed = |why: String| Ran {
        lines: Vec::new(),
        failed: Some(why),
        timed_out: false,
    };
    let supervisor = match crate::workspace::supervisor() {
        Ok(s) => s,
        Err(error) => return failed(error.to_string()),
    };
    let limits = TailLimits {
        tail: LIMIT,
        timeout: deadline.limit,
        grace: GRACE,
    };
    // Kept until the checker has ended.
    let requests = match boxed.map(|_| Input::new(input)).transpose() {
        Ok(requests) => requests,
        Err(error) => return failed(format!("could not run: {error}")),
    };
    let mut command = match boxed.zip(requests.as_ref()) {
        None => {
            let mut command = Command::new(program);
            command.current_dir(dir);
            command
        }
        Some((boxed, requests)) => match sandboxed(program, dir, boxed, &requests.file()) {
            Ok(command) => command,
            Err(error) => return failed(format!("could not run: {error}")),
        },
    };
    let done = match run_tailed_input(&mut command, input.as_bytes(), limits, supervisor) {
        Ok(done) => done,
        Err(error) => return failed(format!("could not run: {error}")),
    };
    let why = match done.end {
        TailedEnd::TimedOut => Some(deadline.said.clone()),
        TailedEnd::Stopped => Some("stopped".to_owned()),
        TailedEnd::Signaled(n) => Some(format!("killed by signal {n}")),
        TailedEnd::Exited(0) if done.stdout.total > LIMIT as u64 => {
            Some(format!("more than {LIMIT} bytes of replies"))
        }
        TailedEnd::Exited(0) => None,
        TailedEnd::Exited(code) => Some(format!("exit {code}")),
    };
    Ran {
        lines: String::from_utf8_lossy(&done.stdout.bytes)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(str::to_owned)
            .collect(),
        failed: why,
        timed_out: done.end == TailedEnd::TimedOut,
    }
}

#[cfg(test)]
mod tests {
    use super::{Path, said};

    #[test]
    fn a_checker_that_was_left_out_is_not_called_absent() {
        assert_eq!(said("x", None), "writfold-check-x is not on PATH");
        assert_eq!(
            said("x", Some(Path::new("/w/bin"))),
            "writfold-check-x was left out: its folder /w/bin is one a session can write"
        );
    }
}
