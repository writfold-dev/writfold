//! A command that is stopped (#1206): the call returns within its bound and
//! a short grace, and nothing it started goes on.
use super::*;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// A `sleep` no other test of this machine has, over by itself in a minute.
fn mark(test: u32) -> String {
    format!("{}.{test}{}", 40 + test, std::process::id())
}

/// The processes running `sleep MARK`.
fn alive(mark: &str) -> Vec<i32> {
    let want = format!("sleep\0{mark}\0");
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    all.filter(|entry| {
        std::fs::read(entry.path().join("cmdline")).is_ok_and(|line| line == want.as_bytes())
    })
    .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
    .collect()
}

/// Stop the ones a test left on purpose.
fn end(found: &[i32]) -> TestResult {
    for pid in found {
        let status = Command::new("kill").arg(pid.to_string()).status();
        status.map_err(|why| why.to_string())?;
    }
    Ok(())
}

fn shell(line: &str) -> Command {
    let mut command = Command::new("sh");
    command
        .args(["-c", line])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Run `command`: stopped by its `timeout`, or by the operator once it says
/// `started` when `esc`. How it ended, what was read and how long it took
/// after the stop was due.
fn stopped(command: Command, esc: bool) -> (Ended, String, Duration) {
    let stop = Arc::new(AtomicBool::new(false));
    let timeout = Duration::from_secs(if esc { 600 } else { 2 });
    let (start, mut said) = (Instant::now(), None);
    let (ended, text) = supervise(
        &writfold_harness::claim::Claimed::unchecked(writfold_harness::wants::Act::Run),
        command,
        (timeout, &stop),
        None,
        &mut |rows| {
            if esc && rows.contains("started") {
                said = Some(Instant::now());
                stop.store(true, Ordering::SeqCst);
            }
        },
    );
    let due = if esc {
        said.map_or(Duration::MAX, |at| at.elapsed())
    } else {
        start.elapsed().saturating_sub(timeout)
    };
    (ended, text, due)
}

/// The grace, and room for a busy machine.
const WITHIN: Duration = Duration::from_secs(12);

/// A process that left the group and its parent keeps the pipes: the call
/// does not wait for it, and names it.
fn kept_open(test: u32, esc: bool) -> TestResult {
    let mark = mark(test);
    let line = format!("(setsid sleep {mark} &); echo started; sleep {mark}9");
    let (ended, text, late) = stopped(shell(&line), esc);
    let left = alive(&mark);
    end(&left)?;
    assert!(late < WITHIN, "returned {late:?} after it was due: {text}");
    assert!(matches!(ended, Ended::TimedOut | Ended::Cancelled));
    assert!(text.contains("started"), "what was read is lost: {text}");
    assert!(text.contains("output may be missing"), "{text}");
    let named = left.first().ok_or("the process that left did not live")?;
    assert!(
        text.contains(&named.to_string()),
        "{named} is not in: {text}"
    );
    Ok(())
}

#[test]
fn a_timeout_does_not_wait_for_what_keeps_the_pipes() -> TestResult {
    kept_open(1, false)
}

#[test]
fn esc_does_not_wait_for_what_keeps_the_pipes() -> TestResult {
    kept_open(2, true)
}

#[test]
fn an_exit_does_not_wait_for_what_keeps_the_pipes() -> TestResult {
    let mark = mark(3);
    let start = Instant::now();
    let stop = Arc::new(AtomicBool::new(false));
    let line = format!("sleep {mark} & echo started");
    let timeout = Duration::from_secs(600);
    let (ended, text) = supervise(
        &writfold_harness::claim::Claimed::unchecked(writfold_harness::wants::Act::Run),
        shell(&line),
        (timeout, &stop),
        None,
        &mut |_| {},
    );
    let left = alive(&mark);
    end(&left)?;
    assert!(start.elapsed() < WITHIN, "{:?}: {text}", start.elapsed());
    assert!(matches!(ended, Ended::Exited(Some(0))), "{text}");
    assert_eq!(left, Vec::<i32>::new(), "it outlived its command: {text}");
    Ok(())
}

/// A child that made a session of its own is still the call's.
#[test]
fn a_child_in_a_group_of_its_own_is_stopped_too() -> TestResult {
    let mark = mark(4);
    let line = format!("setsid sleep {mark} & echo started; wait");
    let (_, text, late) = stopped(shell(&line), false);
    let left = alive(&mark);
    end(&left)?;
    assert!(late < WITHIN, "{late:?}: {text}");
    assert_eq!(left, Vec::<i32>::new(), "{text}");
    Ok(())
}

/// The sandbox is slow to start: a `bwrap` that waits before it is one. A
/// stop in that time leaves nothing to start later.
fn slow_sandbox(test: u32, esc: bool) -> TestResult {
    use std::os::unix::fs::PermissionsExt;
    let (dir, tree) = tree(&format!("slow{test}"))?;
    let mark = mark(test);
    let fake = dir.join("fake");
    std::fs::create_dir_all(&fake).map_err(|why| why.to_string())?;
    let bwrap = fake.join("bwrap");
    let script = format!("#!/bin/sh\necho started\nsleep {mark}\necho never\n");
    std::fs::write(&bwrap, script).map_err(|why| why.to_string())?;
    let mode = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(&bwrap, mode).map_err(|why| why.to_string())?;
    let mut command = sandbox::command(
        &tree,
        &tree,
        sandbox::Program::Shell("true"),
        (false, false),
        (
            &sandbox::Folders::default(),
            &crate::roots::Roots::default(),
        ),
        "s1",
    );
    command.env("PATH", format!("{}:/usr/bin:/bin", fake.display()));
    let (_, text, late) = stopped(command, esc);
    let left = alive(&mark);
    end(&left)?;
    assert!(late < WITHIN, "returned {late:?} after it was due: {text}");
    assert!(
        text.contains("started") && !text.contains("never"),
        "{text}"
    );
    assert_eq!(left, Vec::<i32>::new(), "it lived on: {text}");
    Ok(())
}

#[test]
fn a_timeout_while_the_sandbox_starts_leaves_nothing() -> TestResult {
    slow_sandbox(5, false)
}

#[test]
fn esc_while_the_sandbox_starts_leaves_nothing() -> TestResult {
    slow_sandbox(6, true)
}

/// The harness gone, however it went: the single process watcher ends the
/// command's group (TERM then KILL).
#[test]
fn a_command_does_not_outlive_the_one_that_holds_it() -> TestResult {
    let mark = mark(7);
    let mut command = shell(&format!("sleep {mark}"));
    let (mut child, leader, watcher) =
        writfold_runtime::process::spawn_group(&mut command).map_err(|why| why.to_string())?;
    let start = Instant::now();
    while alive(&mark).is_empty() && start.elapsed() < WITHIN {
        std::thread::sleep(Duration::from_millis(10));
    }
    writfold_runtime::process::end_group(leader, writfold_runtime::process::GRACE);
    drop(watcher);
    let _ = child.wait();
    let left = alive(&mark);
    end(&left)?;
    assert_eq!(left, Vec::<i32>::new());
    Ok(())
}

/// A stopped session command receives TERM before KILL so it can clean up
/// (#1678).
#[test]
fn a_stopped_session_command_gets_term_before_kill() -> TestResult {
    let (dir, _) = tree("term-trap")?;
    let marker = dir.join("cleaned");
    let line = format!(
        "trap 'echo cleaned > \"{}\"; exit 0' TERM; echo started; sleep 30 & wait",
        marker.display()
    );
    let (ended, text, late) = stopped(shell(&line), true);
    assert!(late < WITHIN, "returned {late:?}: {text}");
    assert!(matches!(ended, Ended::Cancelled), "{text}");
    assert_eq!(
        std::fs::read_to_string(&marker).map_err(|why| why.to_string())?,
        "cleaned\n"
    );
    Ok(())
}
