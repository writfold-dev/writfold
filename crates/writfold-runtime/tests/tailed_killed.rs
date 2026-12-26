//! A supervised command does not outlive a process that is killed with no
//! time to stop it (#1546): a gate or a checker goes when its session does.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use writfold_runtime::process::{ProcessSupervisor, TailLimits, run_tailed_input};

type Test = Result<(), Box<dyn std::error::Error>>;

/// Set for the copy of this binary that plays the session.
const SESSION: &str = "WRITFOLD_TEST_SESSION_DIR";

/// The command: a child of a child, so more than the leader has to go.
const COMMAND: &str =
    "cat >/dev/null; sleep 60 & echo $! > \"$1/sleeper\"; echo $$ > \"$1/leader\"; wait";

fn running(pid: &str) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
        !stat
            .rsplit_once(')')
            .is_some_and(|(_, rest)| rest.starts_with(" Z"))
    })
}

fn within(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + limit;
    while !done() {
        if Instant::now() > until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

fn pid(file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    text.ends_with('\n').then(|| text.trim().to_owned())
}

/// The session's part: run the command and wait for it.
fn session(dir: &Path, input: &[u8]) -> Test {
    let supervisor = ProcessSupervisor::enable()?;
    let mut command = Command::new("sh");
    command.args(["-c", COMMAND, "sh"]).arg(dir);
    let limits = TailLimits {
        tail: 1024,
        timeout: Duration::from_secs(60),
        grace: Duration::from_secs(1),
    };
    run_tailed_input(&mut command, input, limits, &supervisor)?;
    Ok(())
}

fn killed(name: &str, input: &str) -> Test {
    if let Some(dir) = std::env::var_os(SESSION) {
        return session(&PathBuf::from(dir), input.as_bytes());
    }
    let dir = std::env::temp_dir().join(format!("writfold-killed-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let mut child = Command::new(std::env::current_exe()?)
        .args(["--exact", name, "--nocapture"])
        .env(SESSION, &dir)
        .spawn()?;
    let started = within(Duration::from_secs(30), || {
        pid(&dir.join("leader")).is_some()
    });
    let pids = [pid(&dir.join("leader")), pid(&dir.join("sleeper"))];
    child.kill()?;
    child.wait()?;
    let _ = std::fs::remove_dir_all(&dir);
    assert!(started, "the command did not start");
    for pid in pids.into_iter().flatten() {
        let gone = within(Duration::from_secs(5), || !running(&pid));
        if !gone {
            let _ = Command::new("kill").args(["-KILL", &pid]).status();
        }
        assert!(gone, "process {pid} outlived its session");
    }
    Ok(())
}

#[test]
fn a_gate_command_goes_with_a_killed_session() -> Test {
    killed("a_gate_command_goes_with_a_killed_session", "")
}

#[test]
fn a_checker_fed_input_goes_with_a_killed_session() -> Test {
    killed(
        "a_checker_fed_input_goes_with_a_killed_session",
        "one line\n",
    )
}

/// The shape a sandbox is started in: a shell that stays between the
/// session and bubblewrap, which `--die-with-parent` watches instead of
/// the session. Skipped where no sandbox can start.
#[test]
fn a_sandbox_behind_a_shell_goes_with_a_killed_session() -> Test {
    const MARK: &str = "61.0731";
    const BOXED: &str = "printf x | { exec bwrap --die-with-parent --new-session --unshare-all --ro-bind / / --proc /proc --dev /dev sleep 61.0731; }";
    if let Some(dir) = std::env::var_os(SESSION) {
        let supervisor = ProcessSupervisor::enable()?;
        let mut command = Command::new("sh");
        command.args(["-c", BOXED]).current_dir(PathBuf::from(dir));
        let limits = TailLimits {
            tail: 1024,
            timeout: Duration::from_secs(60),
            grace: Duration::from_secs(1),
        };
        run_tailed_input(&mut command, &[], limits, &supervisor)?;
        return Ok(());
    }
    if !writfold_runtime::contain::sandbox::available() {
        return Ok(());
    }
    // The processes inside have their own numbers: found by their words.
    let sleepers = || -> Vec<String> {
        let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
        all.filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|pid| {
                std::fs::read(format!("/proc/{pid}/cmdline"))
                    .is_ok_and(|line| line == format!("sleep\0{MARK}\0").as_bytes())
            })
            .filter(|pid| running(pid))
            .collect()
    };
    let mut child = Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "a_sandbox_behind_a_shell_goes_with_a_killed_session",
        ])
        .env(SESSION, std::env::temp_dir())
        .spawn()?;
    let started = within(Duration::from_secs(30), || !sleepers().is_empty());
    child.kill()?;
    child.wait()?;
    let gone = within(Duration::from_secs(5), || sleepers().is_empty());
    for pid in sleepers() {
        let _ = Command::new("kill").args(["-KILL", &pid]).status();
    }
    assert!(started, "the sandbox did not start");
    assert!(gone, "the sandbox outlived its session");
    Ok(())
}
