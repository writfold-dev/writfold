//! A guard rule and the build of the index (#1226). The guard's hooks
//! build no index and wait half a second at most for a process that
//! builds one. A rule that needs a fact of the KB then cannot read it,
//! and an unread fact takes the rule's own action: the call is neither
//! let through in silence nor kept until the hook's timeout, which would
//! let it through as well.
//!
//! One call is not judged while there is no index: the shell command
//! `writfold kb brief`, alone and as written, which builds it. Without
//! that a rule on every shell call would lock an agent out of a new work
//! tree.
mod support;

use serde_json::{Value, json};
use std::time::{Duration, Instant};
use support::index::{dir, index_files};
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::guard::check::{Args, run as check};
use writfold_kb::hook::{HookEnv, run};
use writfold_kb::index::lock::{self, Wait};
use writfold_kb::index::place::Place;
use writfold_kb::workspace::discover;

const COMMIT: &str = "schema = \"writfold-guard-rule/1\"\nid = \"commit\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"run.current\"]\naction = \"deny\"\ndescription = \"commit only in a run\"\n";

fn rule(w: &World, text: &str) -> TestResult {
    let file = w.kb.join(".writfold/guards/commit.toml");
    std::fs::create_dir_all(file.parent().ok_or("no parent")?)?;
    std::fs::write(file, text)?;
    Ok(())
}

/// A rule on every shell call.
const EVERY: &str = "schema = \"writfold-guard-rule/1\"\nid = \"commit\"\nevent = \"pre-tool-use\"\ntools = [\"Bash\"]\nrequire = [\"run.current\"]\naction = \"deny\"\ndescription = \"a shell only in a run\"\n";

/// The decision and its reason for a `git commit` in the code repository.
fn commit(w: &World) -> TestResult<(String, String)> {
    bash(w, "git commit -m x")?.ok_or_else(|| "the call was let through in silence".into())
}

/// The decision and its reason for a shell command in the code
/// repository; `None` when the hook let it through and said nothing.
fn bash(w: &World, command: &str) -> TestResult<Option<(String, String)>> {
    let input = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": "Bash",
        "tool_input": {"command": command}});
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.base.clone(),
        now: Some(NOW),
    };
    let out = run("pre-tool-use", &input.to_string(), &env);
    if out.stdout.trim().is_empty() {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(&out.stdout)?;
    let specific = &value["hookSpecificOutput"];
    let text = |key: &str| {
        specific[key]
            .as_str()
            .map(str::to_owned)
            .ok_or(key.to_owned())
    };
    Ok(Some((
        text("permissionDecision")?,
        text("permissionDecisionReason")?,
    )))
}

#[test]
fn a_rule_that_cannot_read_its_facts_takes_its_action_and_does_not_wait() -> TestResult {
    let w = world(&[])?;
    std::fs::create_dir_all(dir(&w))?;
    rule(&w, COMMIT)?;
    let ws = discover(None, &w.kb)?;
    let place = Place::of(ws.repo.as_ref().ok_or("no repository")?)?;
    // No index, and nobody builds one.
    let (decision, reason) = commit(&w)?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(
        reason.contains(
            "cannot read the KB: there is no index yet. Run `writfold kb brief` by itself, then try again"
        ),
        "{reason}"
    );
    assert_eq!(index_files(&w)?, Vec::<String>::new(), "the guard built");
    // Another process builds it: half a second, not the builder's time.
    let Wait::Held(held) =
        lock::acquire(&place.build_lock(), "rebuild", Duration::ZERO, &|| false)?
    else {
        return Err("the build lock is not free".into());
    };
    let started = Instant::now();
    let (decision, reason) = commit(&w)?;
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(decision, "deny", "{reason}");
    let by = format!(
        "cannot read the KB: its index is being built by pid {} (rebuild, ",
        std::process::id()
    );
    assert!(reason.contains(&by), "{reason}");
    // The rule's own action: a rule that asks, asks.
    rule(&w, &COMMIT.replace("\"deny\"", "\"ask\""))?;
    let (decision, reason) = commit(&w)?;
    assert_eq!(decision, "ask", "{reason}");
    assert!(reason.contains(&by), "{reason}");
    assert_eq!(index_files(&w)?, Vec::<String>::new(), "the guard built");
    drop(held);
    // With an index the rule is judged on the fact itself.
    rule(&w, COMMIT)?;
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{text}");
    let (decision, reason) = commit(&w)?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(!reason.contains("cannot read the KB"), "{reason}");
    Ok(())
}

/// Every form but the command itself, alone.
const NOT_ALONE: [&str; 9] = [
    "writfold kb brief; x",
    "writfold kb brief && x",
    "writfold kb brief\nx",
    "writfold kb brief\n",
    "$(writfold kb brief)",
    "writfold kb brief $(x)",
    "writfold kb brief --json",
    "/tmp/writfold kb brief",
    "cd /tmp && writfold kb brief",
];

#[test]
fn only_the_command_that_builds_the_index_passes_a_rule_on_every_call() -> TestResult {
    let w = world(&[])?;
    std::fs::create_dir_all(dir(&w))?;
    rule(&w, EVERY)?;
    for command in NOT_ALONE.into_iter().chain(["ls", "writfold kb status"]) {
        let (decision, reason) = bash(&w, command)?.ok_or(format!("{command:?} passed"))?;
        assert_eq!(decision, "deny", "{command:?}: {reason}");
        assert!(
            reason.contains("there is no index yet. Run `writfold kb brief` by itself"),
            "{command:?}: {reason}"
        );
    }
    // The command alone passes, with spaces around it or without, also
    // while another process builds the index; the hook builds nothing.
    assert_eq!(bash(&w, "writfold kb brief")?, None);
    assert_eq!(bash(&w, "  writfold kb brief ")?, None);
    let ws = discover(None, &w.kb)?;
    let place = Place::of(ws.repo.as_ref().ok_or("no repository")?)?;
    let Wait::Held(held) =
        lock::acquire(&place.build_lock(), "rebuild", Duration::ZERO, &|| false)?
    else {
        return Err("the build lock is not free".into());
    };
    assert_eq!(bash(&w, "writfold kb brief")?, None);
    let (decision, reason) = bash(&w, "ls")?.ok_or("ls passed")?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(
        reason.contains("its index is being built by pid "),
        "{reason}"
    );
    drop(held);
    assert_eq!(index_files(&w)?, Vec::<String>::new(), "the guard built");
    // The command builds the index, and from then on the rule decides
    // it as any other: there is no run here, so it is refused.
    let brief = Verb::Brief {
        project: None,
        all: false,
    };
    let (text, exit) = w.run(&w.request(brief))?;
    assert!(matches!(exit, 0 | 2), "{text}");
    assert_eq!(index_files(&w)?.len(), 1);
    for command in ["writfold kb brief", "ls"] {
        let (decision, reason) = bash(&w, command)?.ok_or(format!("{command:?} passed"))?;
        assert_eq!(decision, "deny", "{command:?}: {reason}");
        assert!(!reason.contains("cannot read the KB"), "{reason}");
    }
    Ok(())
}

#[test]
fn a_damaged_index_is_no_reason_to_let_the_command_through() -> TestResult {
    let w = world(&[])?;
    rule(&w, EVERY)?;
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{text}");
    // The pointer names a run, so the rule reads the records.
    writfold_kb::runs::set_current(&dir(&w), "run-build")?;
    support::index::damage(&w.index()?, "sqlite_autoindex_records_1")?;
    let (decision, reason) = bash(&w, "writfold kb brief")?.ok_or("it passed")?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(reason.contains("cannot read the KB ("), "{reason}");
    assert_eq!(index_files(&w)?.len(), 1, "the guard rebuilt");
    Ok(())
}

/// `kb guard check` from flags is a command, as a person, a Git hook or a
/// script runs it: it builds the index it needs. From a harness's own
/// event it is asked from that harness's hook, and builds none.
/// Nor is an index that another process keeps to itself: the rule's facts
/// are unread, but not for want of an index, and the command that builds
/// one would change nothing. The rule's action is taken at once.
#[test]
fn a_busy_index_is_no_reason_to_let_the_command_through() -> TestResult {
    let w = world(&[])?;
    rule(&w, EVERY)?;
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{text}");
    let writer = rusqlite::Connection::open(w.index()?)?;
    writer.execute_batch("BEGIN EXCLUSIVE")?;
    let began = Instant::now();
    let (decision, reason) = bash(&w, "writfold kb brief")?.ok_or("it passed")?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(
        reason.contains("cannot read the KB (its index is busy: another process is writing it"),
        "{reason}"
    );
    assert!(!reason.contains("10000 ms"), "{reason}");
    // The hook's five seconds for its work, and not the ten of a command,
    // which is the hook's own timeout: a hook that times out lets the
    // call through (#1270, #1272).
    assert!(began.elapsed() < Duration::from_secs(8), "the hook waited");
    drop(writer);
    assert_eq!(index_files(&w)?.len(), 1, "the guard rebuilt");
    Ok(())
}

/// Another process keeps the index through a whole call of the hook, a
/// call in four directories under two rules: the hook waits its five
/// seconds once and refuses (#1270, #1272). The harness would let the call
/// through at ten. That every wait of a hook comes out of the one is
/// tested where the wait is kept (`index::wait`).
#[test]
fn the_waits_of_one_guard_hook_are_bounded_together() -> TestResult {
    let w = world(&[])?;
    rule(&w, EVERY)?;
    std::fs::write(
        w.kb.join(".writfold/guards/second.toml"),
        COMMIT.replace("\"commit\"", "\"second\""),
    )?;
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{text}");
    let mut command = Vec::new();
    for name in ["a", "b", "c", "d"] {
        let dir = w.code.join(name);
        std::fs::create_dir_all(&dir)?;
        command.push(format!("git -C {} commit -m x", dir.display()));
    }
    let writer = rusqlite::Connection::open(w.index()?)?;
    writer.execute_batch("BEGIN EXCLUSIVE")?;
    let began = Instant::now();
    let (decision, reason) = bash(&w, &command.join(" && "))?.ok_or("it passed")?;
    let took = began.elapsed();
    drop(writer);
    assert_eq!(decision, "deny", "{reason}");
    assert!(reason.contains("its index is busy"), "{reason}");
    println!("the hook took {took:?}");
    assert!(
        took >= Duration::from_millis(4500),
        "it did not wait: {took:?}"
    );
    assert!(
        took < Duration::from_secs(8),
        "more than one wait: {took:?}"
    );
    Ok(())
}

#[test]
fn guard_check_builds_from_flags_and_not_from_a_harness_event() -> TestResult {
    let w = world(&[])?;
    std::fs::create_dir_all(dir(&w))?;
    rule(&w, COMMIT)?;
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW),
    };
    let event = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": "Bash",
        "tool_input": {"command": "git commit -m x"}});
    let from_event = Args {
        from_event: Some(event.to_string()),
        json: true,
        ..Args::default()
    };
    let out = check(&from_event, &env);
    let value: Value = serde_json::from_str(&out.stdout)?;
    assert_eq!(value["decision"], "deny", "{}", out.stdout);
    assert!(
        out.stdout.contains("there is no index yet"),
        "{}",
        out.stdout
    );
    assert_eq!(index_files(&w)?, Vec::<String>::new(), "a hook built");
    let from_flags = Args {
        kind: Some("shell".into()),
        command: Some("git commit -m x".into()),
        json: true,
        ..Args::default()
    };
    let out = check(&from_flags, &env);
    let value: Value = serde_json::from_str(&out.stdout)?;
    assert_eq!(value["decision"], "deny", "{}", out.stdout);
    assert!(out.stdout.contains("no current KB run"), "{}", out.stdout);
    assert_eq!(index_files(&w)?.len(), 1, "the command built no index");
    let out = check(&from_event, &env);
    assert!(out.stdout.contains("no current KB run"), "{}", out.stdout);
    Ok(())
}
