//! Real processes: one that ignores SIGTERM, one that daemonises, one that
//! holds the pipe open, output without end, and the death of the harness.
use super::*;
use crate::tools::run::sandbox::{self, Folders, Program};
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), String>;

/// A `sleep` no other process of this machine has: the mark of one test.
fn mark(test: u32) -> String {
    format!("{}.{test}{}", 300 + test, std::process::id())
}

/// Whether a `sleep MARK` is alive.
fn alive(mark: &str) -> bool {
    let want = format!("sleep\0{mark}\0");
    std::fs::read_dir("/proc").is_ok_and(|all| {
        all.flatten().any(|entry| {
            std::fs::read(entry.path().join("cmdline")).is_ok_and(|line| line == want.as_bytes())
        })
    })
}

fn until(what: &str, mut holds: impl FnMut() -> bool) -> TestResult {
    let start = Instant::now();
    while !holds() {
        if start.elapsed() > Duration::from_secs(20) {
            return Err(format!("never: {what}"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

fn ended(left: &mut Left, patience: Duration) -> Result<Exit, String> {
    let mut exit = None;
    until("the task ends", || {
        exit = left.poll(patience);
        exit.is_some()
    })?;
    exit.ok_or_else(|| "no exit".into())
}

fn said(left: &Left) -> String {
    left.log().drained.shown().0
}

/// `line` in the sandbox a task runs in, or `None` where there is none.
fn contained(line: &str) -> Result<Option<(Dir, Left)>, String> {
    if !sandbox::available() {
        eprintln!("containment is unavailable here; a task is refused, so this is skipped");
        return Ok(None);
    }
    let at = Dir::new("task").map_err(|why| why.to_string())?;
    let tree = std::fs::canonicalize(&at).map_err(|why| why.to_string())?;
    let command = sandbox::command(
        &tree,
        &tree,
        Program::Shell(line),
        (false, false),
        (&Folders::default(), &crate::roots::Roots::default()),
        "s1",
    );
    let left = Left::start(&command).map_err(|why| why.to_string())?;
    Ok(Some((at, left)))
}

fn bare(line: &str) -> Result<Left, String> {
    let mut command = Command::new("sh");
    command.args(["-c", line]);
    Left::start(&command).map_err(|why| why.to_string())
}

#[test]
fn an_exit_comes_after_the_last_line() -> TestResult {
    let Some((_at, mut left)) = contained("echo out; echo err >&2; echo last; exit 3")? else {
        return Ok(());
    };
    assert_eq!(
        ended(&mut left, PATIENCE)?,
        Exit {
            code: 3,
            whole: true
        }
    );
    assert_eq!(said(&left), "out\nerr\nlast\n");
    assert!(left.age() < Duration::from_secs(20));
    assert_eq!(left.log().lines, 3);
    assert_eq!(left.poll(PATIENCE), None, "an exit is said once");
    Ok(())
}

#[test]
fn a_stop_kills_a_child_that_ignores_sigterm() -> TestResult {
    let mark = mark(1);
    let line = format!("trap '' TERM INT HUP; sleep {mark} & echo up; wait");
    let Some((_at, mut left)) = contained(&line)? else {
        return Ok(());
    };
    until("it runs", || alive(&mark) && said(&left) == "up\n")?;
    left.stop();
    until("it is gone", || !alive(&mark))?;
    assert_eq!(left.poll(PATIENCE), None, "a stopped task has no exit");
    Ok(())
}

#[test]
fn a_child_that_daemonises_ends_with_its_task() -> TestResult {
    let mark = mark(2);
    let line = format!("setsid sleep {mark} & echo left");
    let Some((_at, mut left)) = contained(&line)? else {
        return Ok(());
    };
    assert_eq!(ended(&mut left, PATIENCE)?.code, 0);
    until("the daemon is gone", || !alive(&mark))?;
    Ok(())
}

/// Outside a sandbox, where no task runs, a process can leave the group and
/// keep the pipe: the exit is still said, and says output may be missing.
#[test]
fn a_held_pipe_delays_the_exit_only_so_long() -> TestResult {
    let mut left = bare("setsid sleep 3 & echo left")?;
    let began = Instant::now();
    let exit = ended(&mut left, Duration::from_millis(300))?;
    assert_eq!(
        exit,
        Exit {
            code: 0,
            whole: false
        }
    );
    assert!(began.elapsed() < Duration::from_millis(2500));
    assert_eq!(said(&left), "left\n");
    Ok(())
}

#[test]
fn output_without_end_is_bounded_and_can_be_stopped() -> TestResult {
    let Some((_at, mut left)) = contained("yes a-line-of-output")? else {
        return Ok(());
    };
    until("a lot was written", || left.log().drained.total > 8 << 20)?;
    assert_eq!(left.poll(PATIENCE), None);
    left.stop();
    let log = left.log();
    let total = log.drained.total;
    assert!(log.drained.first.len() <= crate::tools::retain::RETAIN);
    assert!(log.drained.last.len() <= super::super::keep::TAIL);
    drop(log);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(left.log().drained.total, total, "output taken after a stop");
    Ok(())
}

/// The harness killed: the kernel closes the pipe the watcher reads, and no
/// process of the task is left, one of another group included.
#[test]
fn nothing_outlives_the_harness() -> TestResult {
    let mark = mark(3);
    let line = format!("setsid sleep {mark} & sleep 600");
    let Some((_at, mut left)) = contained(&line)? else {
        return Ok(());
    };
    until("it runs", || alive(&mark))?;
    drop(left.hold.take());
    until("it is gone", || !alive(&mark))?;
    ended(&mut left, PATIENCE)?;
    Ok(())
}

/// The variable that makes [`a_harness_to_be_killed`] one: the line to leave
/// running, in the sandbox when it starts with `contained:`.
const LEAVE: &str = "WRITFOLD_TEST_LEAVE";

/// Not a test of its own: [`the_harness_killed_takes_its_tasks_with_it`]
/// runs it as another process, to be killed.
#[test]
fn a_harness_to_be_killed() -> TestResult {
    let Ok(line) = std::env::var(LEAVE) else {
        return Ok(());
    };
    let _held = match line.strip_prefix("contained:") {
        Some(line) => contained(line)?.map(|(dir, left)| (Some(dir), left)),
        None => Some((None, bare(&line)?)),
    };
    std::thread::sleep(Duration::from_secs(60));
    Ok(())
}

/// SIGKILL: nothing of the harness runs again, so only the watcher (and, in
/// a sandbox, the sandbox's end) can end the group. Within a second.
#[test]
fn the_harness_killed_takes_its_tasks_with_it() -> TestResult {
    let this = std::env::current_exe().map_err(|why| why.to_string())?;
    let mut lines = vec![(mark(4), format!("sleep {} & wait", mark(4)))];
    if sandbox::available() {
        let line = format!("contained:setsid sleep {} & sleep 600", mark(5));
        lines.push((mark(5), line));
    }
    for (mark, line) in lines {
        // The mark names this process, which the other one is not.
        let mut harness = Command::new(&this)
            .args([
                "--exact",
                "tools::run::leave::tests::a_harness_to_be_killed",
            ])
            .env(LEAVE, line)
            .stdout(Stdio::null())
            .spawn()
            .map_err(|why| why.to_string())?;
        let ran = until("it runs", || alive(&mark));
        harness.kill().map_err(|why| why.to_string())?;
        let killed = Instant::now();
        harness.wait().map_err(|why| why.to_string())?;
        ran?;
        until("it is gone", || !alive(&mark))?;
        assert!(killed.elapsed() < Duration::from_secs(1), "{mark}");
    }
    Ok(())
}
