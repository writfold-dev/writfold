//! `kb hook pre-tool-use` decides before the harness ends it (#1272),
//! through the real binary. A harness ends a hook at its timeout (10 s as
//! the plugin registers it) and then lets the call through, so a hook
//! that is still at work then lets through what its rule refuses.
//!
//! Two things stand in for work that takes too long, and neither is
//! ended by what it stands in for: a Git that does not answer (its own index is a pipe
//! nobody writes, which Git waits to open),
//! and a guard log that cannot be written (a pipe nobody reads). The
//! first the hook ends itself, when its time for work is over, and says
//! so; the second it cannot end, and answers at its deadline from what
//! it has. Each time the rule that matched takes its action, and a call
//! no rule matches passes.
mod own_home;
mod stalled;
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use stalled::Stalled;

type Result<T = (), E = Box<dyn std::error::Error>> = std::result::Result<T, E>;
const WRITFOLD: &str = env!("CARGO_BIN_EXE_writfold");

/// A rule on every shell call, which asks or denies.
const EVERY: &str = "schema = \"writfold-guard-rule/1\"\nid = \"shell\"\nevent = \"pre-tool-use\"\ntools = [\"Bash\"]\nrequire = [\"run.current\"]\naction = \"deny\"\ndescription = \"a shell only in a run\"\n";

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort cleanup of a temp dir"
        )]
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> Result {
    let ok = own_home::command("git")
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .args(args)
        .status()?
        .success();
    match ok {
        true => Ok(()),
        false => Err(format!("git {args:?} failed").into()),
    }
}

/// A committed KB with the rule `action`s on every shell call, its index
/// built, and a program in `bin/git` that never answers.
fn root(name: &str, action: &str) -> Result<Root> {
    let dir = std::env::temp_dir().join(format!("writfold-late-{name}-{}", std::process::id()));
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a leftover from an earlier run may not exist"
    )]
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("home"))?;
    let kb = dir.join("kb");
    fs::create_dir_all(kb.join("inventory/assets"))?;
    fs::create_dir_all(kb.join(".writfold/guards"))?;
    fs::write(
        kb.join("inventory/assets/demo.json"),
        "{\"id\": \"demo\", \"kind\": \"service\", \"name\": \"Demo\"}\n",
    )?;
    let rule = EVERY.replace("\"deny\"", &format!("\"{action}\""));
    fs::write(kb.join(".writfold/guards/shell.toml"), rule)?;
    git(&kb, &["init", "-q"])?;
    git(&kb, &["add", "-A"])?;
    git(
        &kb,
        &["-c", "commit.gpgsign=false", "commit", "-q", "-m", "kb"],
    )?;
    let root = Root(fs::canonicalize(dir)?);
    let built = run(&root, &["kb", "brief"], &[], "")?;
    assert_eq!(built.status.code(), Some(0), "{}", text(&built.stderr));
    Ok(root)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `writfold` in the root's KB, with a home of the root's.
fn writfold(root: &Root, args: &[&str], env: &[(&str, &str)]) -> Command {
    let mut command = stalled::closed(WRITFOLD);
    command
        .args(args)
        .current_dir(root.0.join("kb"))
        .env("HOME", root.0.join("home"))
        .env("WRITFOLD_KB", root.0.join("kb"))
        .env_remove("WRITFOLD_GIT")
        .env_remove("CLAUDE_PLUGIN_OPTION_KB_ROOT")
        .env_remove("CLAUDE_PLUGIN_OPTION_POSTURE")
        .env_remove("WRITFOLD_HOOK_DEADLINE_MS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in env {
        command.env(key, value);
    }
    command
}

fn run(root: &Root, args: &[&str], env: &[(&str, &str)], stdin: &str) -> Result<Output> {
    let mut command = writfold(root, args, env);
    let mut child = command.spawn()?;
    match child
        .stdin
        .take()
        .ok_or("stdin")?
        .write_all(stdin.as_bytes())
    {
        Err(error) if error.kind() != std::io::ErrorKind::BrokenPipe => return Err(error.into()),
        _ => {}
    }
    Ok(child.wait_with_output()?)
}

/// What the hook answered for one call: the decision (`pass` when it
/// printed none) and its reason, what it wrote to stderr, and how long
/// it took.
struct Answer {
    decision: String,
    reason: String,
    stderr: String,
    took: Duration,
}

fn hook(root: &Root, posture: &str, env: &[(&str, &str)], call: &Value) -> Result<Answer> {
    let mut event = serde_json::json!({"session_id": "s", "hook_event_name": "PreToolUse",
        "cwd": root.0.join("kb").display().to_string()});
    for (key, value) in call.as_object().ok_or("a call")? {
        event[key] = value.clone();
    }
    let args = ["kb", "hook", "pre-tool-use", "--posture", posture];
    let began = Instant::now();
    let out = run(root, &args, env, &event.to_string())?;
    let took = began.elapsed();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let stderr = text(&out.stderr);
    if out.stdout.is_empty() {
        return Ok(Answer {
            decision: "pass".into(),
            reason: String::new(),
            stderr,
            took,
        });
    }
    let value: Value = serde_json::from_slice(&out.stdout)?;
    let specific = &value["hookSpecificOutput"];
    let said = |key: &str| {
        specific[key]
            .as_str()
            .map(str::to_owned)
            .ok_or(key.to_owned())
    };
    Ok(Answer {
        decision: said("permissionDecision")?,
        reason: said("permissionDecisionReason")?,
        stderr,
        took,
    })
}

/// How long a Git may wait when the run was stopped under the test.
const LIFE: Duration = Duration::from_secs(60);

/// A pipe nobody opens at the other end: whoever opens it waits.
fn pipe(at: &Path) -> Result {
    let made = own_home::command("mkfifo").arg(at).status()?;
    assert!(made.success(), "mkfifo");
    Ok(())
}

fn bash(command: &str) -> Value {
    serde_json::json!({"tool_name": "Bash", "tool_input": {"command": command}})
}

fn read() -> Value {
    serde_json::json!({"tool_name": "Read", "tool_input": {"file_path": "README.md"}})
}

/// The harness's timeout, as the plugin registers the hook.
const TIMEOUT: Duration = Duration::from_secs(10);

/// A Git that never answers. The hook's reads of Git end when its time
/// for work is over (five eighths of the deadline), and the hook decides
/// by itself: the rule takes its action and says what it could not read.
/// `writfold kb brief` is no way out of a Git that does not answer, so
/// it is decided as any other command.
#[test]
fn a_git_that_does_not_answer_ends_in_the_rules_action() -> Result {
    for action in ["deny", "ask"] {
        let r = root(&format!("git-{action}"), action)?;
        // With a Git that answers the rule reads its fact.
        let answered = hook(&r, "open", &[], &bash("git push"))?;
        assert_eq!(answered.decision, action, "{}", answered.reason);
        assert!(
            !answered.reason.contains("cannot read the KB"),
            "{}",
            answered.reason
        );
        let index = r.0.join("kb/.git/index");
        fs::remove_file(&index)?;
        // Ended before the world is removed, however the case ends.
        let _stalled = Stalled::new(&index, LIFE)?;
        let env = [("WRITFOLD_HOOK_DEADLINE_MS", "4000")];
        for command in ["git push", "writfold kb brief"] {
            let late = hook(&r, "open", &env, &bash(command))?;
            assert_eq!(late.decision, action, "{command}: {}", late.reason);
            assert!(
                late.reason.contains("cannot read the KB (git: "),
                "{}",
                late.reason
            );
            assert!(
                !late.reason.contains("Run `writfold kb brief`"),
                "{}",
                late.reason
            );
            // It ended its work itself, and before the deadline.
            assert!(
                !late.stderr.contains("did not decide within"),
                "{}",
                late.stderr
            );
            assert!(late.took >= Duration::from_millis(2500), "{:?}", late.took);
            assert!(late.took < TIMEOUT, "{:?}", late.took);
        }
        // No rule matches: nothing is read, and the call passes at once.
        let unmatched = hook(&r, "open", &env, &read())?;
        assert_eq!(unmatched.decision, "pass", "{}", unmatched.reason);
        assert!(
            unmatched.took < Duration::from_millis(2500),
            "{:?}",
            unmatched.took
        );
    }
    Ok(())
}

/// Work the hook cannot end: its line in the guard log goes to a pipe
/// nobody reads. At the deadline the hook answers from what it has: the
/// rule matched and its decision was not made in time, so it takes its
/// action, under every posture. A call no rule matches does not come
/// near the log and passes.
#[test]
fn work_that_does_not_end_is_answered_at_the_deadline_with_the_rules_action() -> Result {
    for (action, posture, decided) in [
        ("deny", "open", "deny"),
        ("ask", "open", "ask"),
        ("ask", "ask", "ask"),
        ("ask", "deny", "deny"),
    ] {
        let r = root(&format!("log-{action}-{posture}"), action)?;
        let log = r.0.join("kb/.git/writfold/guard-log.jsonl");
        fs::create_dir_all(log.parent().ok_or("no parent")?)?;
        #[expect(
            clippy::let_underscore_must_use,
            reason = "there is no log yet in a KB no hook has run in"
        )]
        let _ = fs::remove_file(&log);
        pipe(&log)?;
        let env = [("WRITFOLD_HOOK_DEADLINE_MS", "1500")];
        let late = hook(&r, posture, &env, &bash("git push"))?;
        assert_eq!(
            late.decision, decided,
            "{action} under {posture}: {}",
            late.reason
        );
        assert!(
            late.reason
                .contains("the hook's time was over before the KB was read"),
            "{}",
            late.reason
        );
        assert!(
            late.stderr.contains("did not decide within 1500 ms"),
            "{}",
            late.stderr
        );
        assert!(late.took >= Duration::from_millis(1500), "{:?}", late.took);
        assert!(late.took < TIMEOUT, "{:?}", late.took);
        let unmatched = hook(&r, posture, &env, &read())?;
        assert_eq!(unmatched.decision, "pass", "{}", unmatched.reason);
        assert!(
            unmatched.took < Duration::from_millis(1500),
            "{:?}",
            unmatched.took
        );
    }
    Ok(())
}

/// Session start reads Git several times in a row, the brief's on a thread
/// of its own, and the plugin ends it after 30 s (#1550). With a Git that
/// does not answer it ends every read itself, answers, and leaves none.
#[cfg(target_os = "linux")]
#[test]
fn session_start_ends_what_it_reads_git_with() -> Result {
    let r = root("start", "deny")?;
    let kb = r.0.join("kb");
    let index = kb.join(".git/index");
    fs::remove_file(&index)?;
    let _stalled = Stalled::new(&index, LIFE)?;
    let env = [("WRITFOLD_HOOK_DEADLINE_MS", "4000")];
    let event = serde_json::json!({"session_id": "s", "hook_event_name": "SessionStart",
        "source": "startup", "cwd": kb.display().to_string()});
    let began = Instant::now();
    let args = ["kb", "hook", "session-start"];
    let out = run(&r, &args, &env, &event.to_string())?;
    let took = began.elapsed();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(took < TIMEOUT, "{took:?}");
    assert!(
        text(&out.stdout).contains("additionalContext"),
        "{}",
        text(&out.stdout)
    );
    assert_eq!(at_work(&kb)?, Vec::new(), "session start left Git at work");
    Ok(())
}

/// The processes at work in `kb`, and what each sleeps in.
#[cfg(target_os = "linux")]
fn at_work(kb: &Path) -> Result<Vec<(u32, String)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse().ok()) else {
            continue;
        };
        if fs::read_link(entry.path().join("cwd")).is_ok_and(|cwd| cwd == kb) {
            let sleeps_in = fs::read_to_string(entry.path().join("wchan")).unwrap_or_default();
            found.push((pid, sleeps_in));
        }
    }
    Ok(found)
}

/// Asks `of` until it holds, for at most 20 s.
#[cfg(target_os = "linux")]
fn until(what: &str, mut of: impl FnMut() -> Result<bool>) -> Result {
    let began = Instant::now();
    while !of()? {
        if began.elapsed() > Duration::from_secs(20) {
            return Err(format!("not within 20 s: {what}").into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// A hook that is killed while Git waits, as when a run is stopped, leaves
/// Git behind. The test ends it: by dropping the pipe's guard, and, for a
/// run stopped so hard that nothing is dropped, by the pipe's own life.
#[cfg(target_os = "linux")]
#[test]
fn a_git_left_by_a_killed_hook_is_ended() -> Result {
    for (name, life, dropped) in [
        ("dropped", LIFE, true),
        ("alone", Duration::from_secs(5), false),
    ] {
        let r = root(&format!("left-{name}"), "deny")?;
        let kb = r.0.join("kb");
        let index = kb.join(".git/index");
        fs::remove_file(&index)?;
        let stalled = Stalled::new(&index, life)?;
        let env = [("WRITFOLD_HOOK_DEADLINE_MS", "60000")];
        let args = ["kb", "hook", "pre-tool-use", "--posture", "open"];
        let mut hook = writfold(&r, &args, &env).spawn()?;
        let mut event = bash("git push");
        event["session_id"] = "s".into();
        event["hook_event_name"] = "PreToolUse".into();
        event["cwd"] = kb.display().to_string().into();
        let mut stdin = hook.stdin.take().ok_or("stdin")?;
        stdin.write_all(event.to_string().as_bytes())?;
        drop(stdin);
        let id = hook.id();
        let waits = |(pid, sleeps_in): &(u32, String)| *pid != id && sleeps_in.contains("partner");
        until("Git waits on the pipe", || {
            Ok(at_work(&kb)?.iter().any(waits))
        })?;
        hook.kill()?;
        hook.wait()?;
        assert!(at_work(&kb)?.iter().any(waits), "Git ended with its hook");
        match dropped {
            true => drop(stalled),
            false => std::mem::forget(stalled),
        }
        until("no Git is left", || Ok(at_work(&kb)?.is_empty()))?;
    }
    Ok(())
}
