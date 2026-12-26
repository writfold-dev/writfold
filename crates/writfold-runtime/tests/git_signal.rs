//! A Git child that a signal ended, and that Writfold did not stop (#1442).
//!
//! Git ends with SIGBUS, and not a word, when a tracked file it has
//! mapped is cut short by another process that saves it in place. Here a
//! stand-in for Git ends itself with that signal on its first starts and
//! is Git after them, so the order is forced, not waited for. A command
//! that only reads is run once more; one that writes is not; and the
//! error names the command and the signal.
//!
//! Git's stand-in must be a native executable, so it is this test binary
//! under the name `git`, which is why the binary has its own `main`
//! (`harness = false`).
use rustix::process::{Signal, getpid, kill_process};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use writfold_domain::ByteCount;
use writfold_runtime::fs::{ContainedRoot, RelativePath};
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{
    GitBudgets, GitError, GitExecutable, KbRepository, gate_worktree_remove, kb_status,
};
use writfold_runtime::process::{ProcessError, ProcessSupervisor};
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const NAME: &str = "a_read_a_signal_ended_is_run_once_more_and_a_write_is_not";

fn main() -> ExitCode {
    let exe = std::env::current_exe().unwrap_or_default();
    if exe.file_name().is_some_and(|name| name == "git") {
        return stand_in(&exe);
    }
    // What `cargo test` passes: a listing, or names to run or to skip.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--list") {
        println!("{NAME}: test\n\n1 test, 0 benchmarks");
        return ExitCode::SUCCESS;
    }
    let skipped = (args.windows(2)).any(|pair| pair[0] == "--skip" && NAME.contains(&pair[1]));
    let mut named = (args.iter().enumerate())
        .filter(|(at, arg)| !arg.starts_with('-') && (*at == 0 || args[at - 1] != "--skip"))
        .map(|(_, arg)| arg)
        .peekable();
    if skipped || (named.peek().is_some() && !named.any(|name| NAME.contains(name.as_str()))) {
        println!("test {NAME} ... filtered out");
        return ExitCode::SUCCESS;
    }
    match test() {
        Ok(()) => {
            println!("test {NAME} ... ok");
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("test {NAME} ... FAILED\n{error}");
            ExitCode::FAILURE
        }
    }
}

/// Git's stand-in: it notes its start beside itself, waits the
/// milliseconds in `slow`, ends itself with SIGBUS as long as the starts
/// are no more than the number in `ended`, and is the Git named in `real`
/// after that.
fn stand_in(exe: &Path) -> ExitCode {
    let base = exe.parent().unwrap_or(Path::new("/"));
    let read = |name: &str| std::fs::read_to_string(base.join(name)).unwrap_or_default();
    let starts = read("starts").lines().count() + 1;
    if std::fs::write(base.join("starts"), "start\n".repeat(starts)).is_err() {
        return ExitCode::from(90);
    }
    std::thread::sleep(Duration::from_millis(
        read("slow").trim().parse().unwrap_or(0),
    ));
    if starts <= read("ended").trim().parse().unwrap_or(0) {
        // The first one only takes away the handler that the standard
        // library has for this signal; the second ends the process.
        for _ in 0..2 {
            if kill_process(getpid(), Signal::BUS).is_err() {
                return ExitCode::from(91);
            }
        }
        std::thread::sleep(Duration::from_secs(5));
        return ExitCode::from(92);
    }
    let error = Command::new(read("real").trim())
        .args(std::env::args_os().skip(1))
        .exec();
    eprintln!("the stand-in could not start Git: {error}");
    ExitCode::from(93)
}

struct Stage<'a> {
    base: PathBuf,
    root: ContainedRoot,
    supervisor: &'a ProcessSupervisor,
}

impl Stage<'_> {
    /// The stand-in, set to end itself in its first `ended` starts.
    fn git(&self, ended: usize) -> TestResult<writfold_runtime::fs::PinnedFile> {
        std::fs::write(self.base.join("starts"), "")?;
        std::fs::write(self.base.join("ended"), ended.to_string())?;
        std::fs::write(self.base.join("slow"), "0")?;
        Ok(self.root.pin(&RelativePath::new("git")?)?)
    }

    fn starts(&self) -> TestResult<usize> {
        Ok(std::fs::read_to_string(self.base.join("starts"))?
            .lines()
            .count())
    }

    fn admit<'f>(
        &'f self,
        file: &'f writfold_runtime::fs::PinnedFile,
    ) -> TestResult<GitExecutable<'f>> {
        let limit = ByteCount::new(1 << 30)?;
        Ok(GitExecutable::admit_for_process(
            file,
            limit,
            self.supervisor,
        )?)
    }
}

fn test() -> TestResult {
    let dir = Dir::new("signal")?;
    let base = std::fs::canonicalize(dir.path())?;
    let found = std::env::var_os("PATH")
        .and_then(|path| {
            std::env::split_paths(&path)
                .map(|p| p.join("git"))
                .find(|git| git.is_file())
        })
        .ok_or("git is not on PATH")?;
    std::fs::write(base.join("real"), found.to_str().ok_or("a path of Git")?)?;
    std::fs::copy(std::env::current_exe()?, base.join("git"))?;
    let tree = base.join("tree");
    let made = (Command::new(&found).args(["init", "-q"]).arg(&tree)).status()?;
    if !made.success() {
        return Err("git init".into());
    }
    let git_dir = tree.join(".git");
    let reads = KbRepository {
        git_dir: &git_dir,
        work_tree: Some(&tree),
        programs: Programs::Off,
    };
    let bytes = ByteCount::new(1 << 20)?;
    let budgets = GitBudgets::new(bytes, bytes, bytes, Duration::from_secs(60));
    let going = AtomicBool::new(false);
    let supervisor = ProcessSupervisor::enable()?;
    let stage = Stage {
        root: ContainedRoot::open(&base)?,
        base,
        supervisor: &supervisor,
    };

    // A read whose first start a signal ended answers from its second.
    let file = stage.git(1)?;
    let status = kb_status(&stage.admit(&file)?, reads, ".", budgets, &going)?;
    expect(status.head.is_none(), "a status of a new repository")?;
    expect(stage.starts()? == 2, "one start after the signal")?;

    // A signal in both starts is the error, with the command and the
    // signal in it, and there is no third start.
    let file = stage.git(2)?;
    let Err(error) = kb_status(&stage.admit(&file)?, reads, ".", budgets, &going) else {
        return Err("a read answered though a signal ended both starts".into());
    };
    let said = error.to_string();
    expect(
        matches!(&error, GitError::Signaled { command, signal: 7, .. } if command == "status"),
        &said,
    )?;
    let begins = "`status` was ended by signal 7 (SIGBUS), which Writfold did not send";
    expect(said.starts_with(begins), &said)?;
    expect(stage.starts()? == 2, "no third start of a read")?;

    // A write is started once, whatever ended it.
    let file = stage.git(1)?;
    let gone = stage.base.join("gone");
    let removed = gate_worktree_remove(&stage.admit(&file)?, &git_dir, &gone, budgets, &going);
    expect(
        matches!(&removed, Err(GitError::Signaled { command, signal: 7, .. }) if command == "worktree"),
        &format!("{removed:?}"),
    )?;
    expect(stage.starts()? == 1, "a write is not run again")?;

    // The second start has what is left of the command's time, not the
    // whole of it again: each start takes two thirds of the time here, so
    // the second cannot answer.
    let file = stage.git(1)?;
    std::fs::write(stage.base.join("slow"), "1000")?;
    let short = GitBudgets::new(bytes, bytes, bytes, Duration::from_millis(1500));
    let late = kb_status(&stage.admit(&file)?, reads, ".", short, &going);
    expect(
        matches!(&late, Err(GitError::Process(ProcessError::Deadline))),
        &format!("{late:?}"),
    )
}

fn expect(holds: bool, what: &str) -> TestResult {
    match holds {
        true => Ok(()),
        false => Err(format!("not so: {what}").into()),
    }
}
