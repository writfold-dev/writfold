//! One orderly end for `SIGTERM`, `SIGINT` and `SIGHUP` in a sitting with
//! no terminal (#1545): the gate's command is stopped, Core closes its
//! attempt, the journal ends the session and the process dies of the
//! signal. An end that cannot finish leaves after its limit, and at once at
//! a second signal. A signal that was ignored when the process began stays
//! ignored. The sitting at a terminal is `hangup_pty.py`'s.
use super::*;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// A number of seconds no other test, and no other run of this one, sleeps
/// for: what an earlier run left behind is not taken for this one's.
fn seconds(scene: u32) -> String {
    format!("313.{}{scene}", std::process::id())
}

/// A gate whose command sleeps for `seconds`.
fn slow_world(name: &str, seconds: &str) -> TestResult<(Dir, PathBuf, String)> {
    let (dir, kb, run) = world(name)?;
    std::fs::remove_file(kb.join(".writfold/guards/guidelines-first.toml"))?;
    std::fs::remove_file(kb.join(".writfold/guards/look-it-up.toml"))?;
    let gate = format!(
        "schema = \"writfold-gate/1\"\nid = \"slow\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"sleep\", \"{seconds}\"]\ntimeout_seconds = 600\nscope = [\"inventory/**\"]\noutputs = []\n"
    );
    put(&kb.join(".writfold/gates/slow.toml"), &gate)?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "gate"])?;
    let script = r#"{"prompt": "Run the slow gate.",
 "turns": [[{"call": {"tool": "kb", "kind": "kb", "subject": "gate run slow"}}], ["done"]]}"#;
    put(&script_of(&kb), script)?;
    Ok((dir, kb, run))
}

/// The session started, under `before` when it names a program, with the
/// three signals at their defaults: a session leaves alone what was
/// ignored when it began, and a runner passes that on (a shell's `&`
/// ignores the interrupt).
fn started(kb: &Path, run: &str, session: &str, before: &[&str]) -> TestResult<Child> {
    let mut command = writfold_runtime::testdir::command("env");
    command
        .arg("--default-signal=HUP,INT,TERM")
        .args(before)
        .arg(env!("CARGO_BIN_EXE_writfold-agent"));
    command
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--run", run, "--session", session, "--script"])
        .arg(script_of(kb))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(command.spawn()?)
}

/// Whether a `sleep` for `seconds` runs.
fn sleeping(seconds: &str) -> bool {
    let wanted = format!("sleep\0{seconds}\0");
    let Ok(all) = std::fs::read_dir("/proc") else {
        return false;
    };
    all.flatten()
        .filter_map(|entry| std::fs::read(entry.path().join("cmdline")).ok())
        .any(|words| words == wanted.as_bytes())
}

fn until(what: impl Fn() -> bool, seconds: u64) -> bool {
    let end = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < end {
        if what() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    what()
}

fn signal(child: &Child, name: &str) -> TestResult {
    let sent = writfold_runtime::testdir::command("kill")
        .args(["-s", name, &child.id().to_string()])
        .status()?;
    if sent.success() {
        Ok(())
    } else {
        Err(format!("kill -s {name} failed").into())
    }
}

/// How long a test waits for an end the process itself gives 5 s.
const GIVEN: u64 = 8;

/// What a process that should have ended is doing: its signal masks, what
/// each thread waits in and what it holds open.
fn doing(pid: u32) -> String {
    let told = |path: String| std::fs::read_to_string(path).unwrap_or_default();
    let status = told(format!("/proc/{pid}/status"));
    let mut rows: Vec<String> = (status.lines())
        .filter(|line| line.starts_with("Sig"))
        .map(str::to_owned)
        .collect();
    let tasks = std::fs::read_dir(format!("/proc/{pid}/task"));
    for task in tasks.into_iter().flatten().flatten() {
        let task = task.path().display().to_string();
        let stat = told(format!("{task}/stat"));
        let state = stat.rsplit(')').next().unwrap_or_default();
        rows.push(format!(
            "thread {} {} {}",
            told(format!("{task}/comm")).trim(),
            state.split_whitespace().next().unwrap_or_default(),
            told(format!("{task}/wchan")),
        ));
    }
    let held = std::fs::read_dir(format!("/proc/{pid}/fd"));
    for fd in held.into_iter().flatten().flatten() {
        let to = std::fs::read_link(fd.path()).unwrap_or_default();
        rows.push(format!("fd {:?} {}", fd.file_name(), to.display()));
    }
    rows.join("\n")
}

/// How the process ended and how long it took, or an error after
/// `seconds` that says what it was doing, with the process killed.
fn ended(child: &mut Child, seconds: u64, journal: &Path) -> TestResult<(ExitStatus, Duration)> {
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(seconds) {
        if let Some(status) = child.try_wait()? {
            return Ok((status, began.elapsed()));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let doing = doing(child.id());
    child.kill()?;
    child.wait()?;
    let journal = std::fs::read_to_string(journal).unwrap_or_default();
    let mut last: Vec<&str> = journal.lines().rev().take(3).collect();
    last.reverse();
    eprintln!("{doing}\nthe journal ends:\n{}", last.join("\n"));
    Err(format!("the process did not end within {seconds} s").into())
}

/// What an orderly end leaves: no attempt open, the journal ending the
/// session, the gate's command gone.
fn left_in_order(kb: &Path, run: &str, session: &str, seconds: &str) -> TestResult {
    let ledger = std::fs::read_to_string(ledger_of(kb, run)).unwrap_or_default();
    let count = |key: &str| ledger.lines().filter(|line| line.contains(key)).count();
    assert_eq!(count("\"attempt\""), count("\"closed\""), "{ledger}");
    let journal = std::fs::read_to_string(journal_of(kb, session))?;
    let last = journal.lines().last().unwrap_or_default();
    assert!(
        journal.ends_with('\n') && last.contains("session-end"),
        "{last}"
    );
    assert!(
        journal.contains("\"session_end\":\"interrupted\""),
        "{journal}"
    );
    assert!(
        until(|| !sleeping(seconds), 2),
        "the gate's command still runs"
    );
    Ok(())
}

fn ledger_of(kb: &Path, run: &str) -> PathBuf {
    kb.join(".git/writfold/attempts")
        .join(format!("{run}.jsonl"))
}

#[test]
fn each_signal_ends_a_sitting_with_no_terminal_in_order_and_it_dies_of_the_signal() -> TestResult {
    // The gate runs contained through the agent, or not at all.
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    for (name, number, scene) in [("TERM", 15, 1), ("INT", 2, 2), ("HUP", 1, 3)] {
        let seconds = &seconds(scene);
        let (_dir, kb, run) = slow_world(&format!("signal-{name}"), seconds)?;
        let mut child = started(&kb, &run, "s-sig", &[])?;
        assert!(
            until(|| sleeping(seconds), 60),
            "{name}: the gate never ran"
        );
        signal(&child, name)?;
        let (got, took) = ended(&mut child, GIVEN, &journal_of(&kb, "s-sig"))?;
        // Of the signal, not with a code: a caller sees what it sent.
        assert_eq!(got.signal(), Some(number), "{name}: {got}, after {took:?}");
        let ledger = std::fs::read_to_string(ledger_of(&kb, &run))?;
        assert!(ledger.contains("\"closed\""), "{name}: {ledger}");
        left_in_order(&kb, &run, "s-sig", seconds)?;
    }
    Ok(())
}

#[test]
fn a_sitting_that_timeout_stops_ends_in_order() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let seconds = &seconds(4);
    let (_dir, kb, run) = slow_world("signal-timeout", seconds)?;
    // `timeout` signals the process and then its whole group: one telling.
    let before = ["timeout", "--preserve-status", "-s", "TERM", "4"];
    let mut child = started(&kb, &run, "s-sig", &before)?;
    let (got, took) = ended(&mut child, 12, &journal_of(&kb, "s-sig"))?;
    // `timeout` says how its command died as a shell does.
    assert_eq!(got.code(), Some(143), "after {took:?}");
    left_in_order(&kb, &run, "s-sig", seconds)
}

#[test]
fn a_signal_ignored_when_the_process_began_stays_ignored() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    // As under `nohup`, and as a job that a script started with `&`.
    for (name, scene) in [("HUP", 5), ("INT", 6)] {
        let seconds = &seconds(scene);
        let (_dir, kb, run) = slow_world(&format!("signal-ignored-{name}"), seconds)?;
        let ignoring = format!("trap '' {name}; exec \"$@\"");
        let mut child = started(&kb, &run, "s-sig", &["sh", "-c", &ignoring, "sh"])?;
        assert!(
            until(|| sleeping(seconds), 60),
            "{name}: the gate never ran"
        );
        signal(&child, name)?;
        std::thread::sleep(Duration::from_millis(1500));
        assert!(child.try_wait()?.is_none(), "{name}: the session ended");
        assert!(sleeping(seconds), "{name}: the gate's command was stopped");
        let journal = std::fs::read_to_string(journal_of(&kb, "s-sig"))?;
        assert!(!journal.contains("\"interrupt\""), "{name}: {journal}");
        // One that was not ignored still ends it in order.
        signal(&child, "TERM")?;
        let (got, took) = ended(&mut child, GIVEN, &journal_of(&kb, "s-sig"))?;
        assert_eq!(got.signal(), Some(15), "{name}: {got}, after {took:?}");
        left_in_order(&kb, &run, "s-sig", seconds)?;
    }
    Ok(())
}

#[test]
fn a_last_word_that_cannot_be_written_does_not_panic() -> TestResult {
    let (_dir, kb, run) = world("signal-full")?;
    // No script is there: the session cannot start, and says so on a
    // standard error that takes nothing.
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full")?;
    let done = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(&kb)
        .arg("--kb")
        .arg(&kb)
        .args(["--run", &run, "--session", "s-sig", "--script"])
        .arg(kb.join("no-such-script.json"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(full)
        .status()?;
    assert_eq!(done.code(), Some(1), "{done}");
    Ok(())
}

#[test]
fn an_end_that_cannot_finish_leaves_after_its_limit_and_at_once_at_a_second_signal() -> TestResult {
    // What is sent after the first `TERM`, and when; whether it leaves at once.
    let scenes = [
        ("limit", None, false),
        ("twice", Some(("TERM", 1000)), true),
        // `timeout` and a shell tell a process and then its group.
        ("same", Some(("TERM", 100)), false),
        // A closing terminal tells its hangup twice.
        ("hangup", Some(("HUP", 1000)), false),
    ];
    for (name, second, at_once) in scenes {
        let (_dir, kb, run) = world(&format!("signal-{name}"))?;
        std::fs::remove_file(kb.join(".writfold/guards/guidelines-first.toml"))?;
        std::fs::remove_file(kb.join(".writfold/guards/look-it-up.toml"))?;
        // A request nobody answers never returns, and no stop reaches it:
        // the turn cannot end in order.
        let script = r#"{"prompt": "Read the config.",
 "turns": [[{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}], "hold"]}"#;
        put(&script_of(&kb), script)?;
        let mut child = started(&kb, &run, "s-sig", &[])?;
        let journal = journal_of(&kb, "s-sig");
        let reading = || {
            std::fs::read_to_string(&journal)
                .is_ok_and(|text| text.contains("\"subject\":\"src/config.rs\""))
        };
        assert!(until(reading, 60), "{name}: the read never began");
        // The call is answered at once; the next request is the one held.
        std::thread::sleep(Duration::from_millis(500));
        let first = Instant::now();
        signal(&child, "TERM")?;
        if let Some((again, after)) = second {
            std::thread::sleep(Duration::from_millis(after));
            signal(&child, again)?;
        }
        let (got, took) = ended(&mut child, 12, &journal_of(&kb, "s-sig"))?;
        assert_eq!(got.signal(), Some(15), "{name}: {got}, after {took:?}");
        if at_once {
            assert!(took < Duration::from_secs(3), "{name}: {took:?}");
        } else {
            // Not at once: the end was given its time first, counted from
            // the first signal and not from the one sent after it.
            let given = first.elapsed();
            assert!(given >= Duration::from_secs(5), "{name}: {given:?}");
        }
    }
    Ok(())
}

/// A provider that takes one request and never answers it; whether the
/// request came.
fn silent() -> TestResult<(String, std::sync::Arc<std::sync::atomic::AtomicBool>)> {
    use std::io::Read;
    use std::sync::atomic::{AtomicBool, Ordering};
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", listener.local_addr()?);
    let came = std::sync::Arc::new(AtomicBool::new(false));
    let seen = came.clone();
    std::thread::spawn(move || {
        let Ok((mut socket, _)) = listener.accept() else {
            return;
        };
        let mut chunk = [0u8; 4096];
        if socket.read(&mut chunk).is_ok() {
            seen.store(true, Ordering::SeqCst);
        }
        // Held open: the answer never comes.
        std::thread::sleep(Duration::from_secs(60));
        drop(socket);
    });
    Ok((base, came))
}

#[test]
fn a_request_in_flight_ends_at_a_signal_and_the_session_with_it() -> TestResult {
    let (_dir, kb, run) = world("signal-request")?;
    let (base, came) = silent()?;
    let mut child = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(&kb)
        .arg("--kb")
        .arg(&kb)
        .args(["--run", &run, "--session", "s-sig", "--model", "openai"])
        .args(["--prompt", "Check the config default."])
        .env("OPENAI_API_KEY", "sk-test-SIGNAL-SENTINEL-0123456789")
        // Never the operator's own stored sign-in.
        .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
        .env("OPENAI_BASE_URL", base)
        .env("XDG_STATE_HOME", kb.with_file_name("state"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let asked = || came.load(std::sync::atomic::Ordering::SeqCst);
    assert!(until(asked, 60), "the request never came");
    std::thread::sleep(Duration::from_millis(300));
    signal(&child, "TERM")?;
    let (got, took) = ended(&mut child, GIVEN, &journal_of(&kb, "s-sig"))?;
    assert_eq!(got.signal(), Some(15), "{got}, after {took:?}");
    let journal = std::fs::read_to_string(journal_of(&kb, "s-sig"))?;
    let last = journal.lines().last().unwrap_or_default();
    assert!(last.contains("session-end"), "{last}");
    Ok(())
}
