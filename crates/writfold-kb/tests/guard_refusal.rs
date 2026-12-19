//! A refusal accounts for its call (#392): a guard rule's refusal names the
//! command it was for and the run it read with the pointer that chose it;
//! a refused call with members that would have passed alone gets one more
//! line that counts and names them; a pointer other than the session's,
//! with another run open, names the way to attach to it; a blocking stop
//! rule names the run; `guard check --json` carries the members.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, world};
use writfold_kb::hook::{HookEnv, HookOutput, run};

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const OTHER: &str = "run-20261102T090000Z-d4e5f6";
const COMMIT: &str = "schema = \"writfold-guard-rule/1\"\nid = \"commit\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"run.current\", \"gates.met\"]\naction = \"deny\"\n";
const PUSH: &str = "schema = \"writfold-guard-rule/1\"\nid = \"push\"\nevent = \"pre-tool-use\"\ncommands = [\"git push\"]\nrequire = [\"gates.met\"]\naction = \"ask\"\n";
const STOP: &str = "schema = \"writfold-guard-rule/1\"\nid = \"close-out\"\nevent = \"stop\"\nrequire = [\"gates.met\"]\naction = \"block\"\nlimit = 1\n";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

/// A world with the `commit` and `push` rules, `RUN` current through the
/// shared pointer.
fn rules() -> TestResult<World> {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/commit.toml"), COMMIT)?;
    put(&w.kb.join(".writfold/guards/push.toml"), PUSH)?;
    put(&w.kb.join(".git/writfold/current-run"), &format!("{RUN}\n"))?;
    Ok(w)
}

fn hook(w: &World, name: &str, input: Value) -> HookOutput {
    let mut event = json!({"session_id": "s1", "cwd": w.kb.display().to_string(),
                           "hook_event_name": name});
    if let (Some(map), Value::Object(more)) = (event.as_object_mut(), input) {
        map.extend(more);
    }
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.base.clone(),
        now: Some(NOW + 3600),
    };
    run(name_of(name), &event.to_string(), &env)
}

fn name_of(event: &str) -> &'static str {
    match event {
        "Stop" => "stop",
        _ => "pre-tool-use",
    }
}

/// The decision and reason of a Bash line (`allow` when silent).
fn bash(w: &World, line: &str) -> TestResult<(String, String)> {
    let input = json!({"tool_name": "Bash", "tool_input": {"command": line}});
    let out = hook(w, "PreToolUse", input);
    if out.stdout.is_empty() {
        return Ok(("allow".into(), String::new()));
    }
    let value: Value = serde_json::from_str(&out.stdout)?;
    let specific = &value["hookSpecificOutput"];
    let d = specific["permissionDecision"].as_str().ok_or("decision")?;
    let r = specific["permissionDecisionReason"]
        .as_str()
        .ok_or("reason")?;
    Ok((d.into(), r.into()))
}

#[test]
fn one_command_names_itself_and_the_run_with_no_second_line() -> TestResult {
    let w = rules()?;
    let (decision, reason) = bash(&w, "git commit -m x")?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(reason.contains("refused for `git commit -m`;"), "{reason}");
    assert!(
        reason.contains(&format!("run {RUN} (the clone's shared pointer")),
        "{reason}"
    );
    assert!(!reason.contains("the whole call"), "{reason}");
    Ok(())
}

#[test]
fn the_commands_refused_with_it_are_counted_and_named() -> TestResult {
    let w = rules()?;
    let (decision, reason) = bash(&w, "cargo fmt && git add -A && git commit -m x")?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(reason.contains("refused for `git commit -m`"), "{reason}");
    assert!(
        reason.contains(
            "2 other commands of it (`cargo fmt`, `git add -A`) were not refused on their own"
        ),
        "{reason}"
    );
    assert!(reason.contains("Re-issue them on their own."), "{reason}");
    Ok(())
}

#[test]
fn several_refused_each_name_their_own_command() -> TestResult {
    let w = rules()?;
    let (decision, reason) = bash(&w, "git commit -m x && ls && git push origin")?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(reason.contains("rule commit") && reason.contains("refused for `git commit -m`"));
    assert!(
        reason.contains("rule push") && reason.contains("refused for `git push origin`"),
        "{reason}"
    );
    assert!(
        reason.contains("1 other command of it (`ls`) was not refused on its own"),
        "{reason}"
    );
    Ok(())
}

#[test]
fn another_open_run_names_the_way_to_attach() -> TestResult {
    let w = rules()?;
    let (_, reason) = bash(&w, "git commit -m x")?;
    assert!(!reason.contains("kb resume"), "one run open: {reason}");
    let manifest = format!(
        "{{\"run_id\": \"{OTHER}\", \"task\": \"t\", \"project\": \"harbor\", \"mode\": \"authoring\", \"created\": \"2026-11-02T09:00:00Z\", \"state\": \"open\"}}\n"
    );
    put(&w.kb.join(format!("runs/{OTHER}/manifest.json")), &manifest)?;
    let (_, reason) = bash(&w, "git commit -m x")?;
    assert!(
        reason
            .contains("next: if this session works in another run: writfold kb resume RUN --here"),
        "{reason}"
    );
    // The session's own pointer chose the run: nothing to attach.
    put(
        &w.kb.join(".git/writfold/current-run.d/session-s1"),
        &format!("{RUN}\n"),
    )?;
    let (_, reason) = bash(&w, "git commit -m x")?;
    assert!(
        reason.contains(&format!("run {RUN} (this session's pointer)")),
        "{reason}"
    );
    assert!(!reason.contains("kb resume"), "{reason}");
    Ok(())
}

#[test]
fn a_blocking_stop_rule_names_the_run() -> TestResult {
    let w = rules()?;
    put(&w.kb.join(".writfold/guards/close-out.toml"), STOP)?;
    let input = json!({"stop_hook_active": false, "last_assistant_message": "done"});
    let out = hook(&w, "Stop", input);
    let value: Value = serde_json::from_str(&out.stdout)?;
    assert_eq!(value["decision"], "block", "{value}");
    let reason = value["reason"].as_str().unwrap_or("");
    assert!(
        reason.contains(&format!("run {RUN} (the clone's shared pointer")),
        "{reason}"
    );
    Ok(())
}

/// #714: what a command runs, when it is literal, is judged as if it were
/// written out.
#[test]
fn a_command_inside_a_shell_a_substitution_or_a_runner_is_judged() -> TestResult {
    let w = rules()?;
    for line in [
        "bash -c 'git commit -m x'",
        "sh -c \"cd . && git commit -m x\"",
        "eval git commit -m x",
        "echo \"$(git commit -m x)\"",
        "git ls-files | xargs git commit -m",
        "find . -name '*.md' -exec git commit -m x {} \\;",
        "timeout 5 git commit -m x",
    ] {
        let (decision, reason) = bash(&w, line)?;
        assert_eq!(decision, "deny", "{line}: {reason}");
    }
    let (decision, reason) = bash(&w, "bash -c 'echo hi' && git status")?;
    assert_eq!((decision.as_str(), reason.as_str()), ("allow", ""));
    Ok(())
}

/// A8: a refused call names the members nobody judged: a program that runs
/// its arguments, and a command past the fourth directory of one call.
/// A call that passes says nothing of them.
#[test]
fn a_refused_call_names_what_nobody_judged() -> TestResult {
    let w = rules()?;
    let (decision, reason) = bash(&w, "bash -c \"$CMD\" && git commit -m x")?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(
        reason.contains("not judged: `bash -c $CMD` (runs its arguments)."),
        "{reason}"
    );
    let (decision, reason) = bash(&w, "bash -c \"$CMD\" && git status")?;
    assert_eq!((decision.as_str(), reason.as_str()), ("allow", ""));
    let mut line = Vec::new();
    for name in ["a", "b", "c", "d", "e"] {
        let dir = w.base.join(name);
        std::fs::create_dir_all(&dir)?;
        line.push(format!("cd {} && git commit -m {name}", dir.display()));
    }
    let (decision, reason) = bash(&w, &line.join("; "))?;
    assert_eq!(decision, "deny", "{reason}");
    assert!(
        reason.contains("not judged: `git commit -m` (more directories than one call judges)."),
        "{reason}"
    );
    Ok(())
}
