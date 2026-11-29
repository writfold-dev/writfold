//! The session ledger and `saw:` requirements (#186, first slice): a
//! lookup then a search passes and a search first is refused; a cut
//! between them, or a worker's search after the main conversation's
//! lookup, is refused; a torn line reads unknown, not unmet; a binding
//! that does not report the kind says so; with no `saw:` rule nothing is
//! written; `guard record` writes what another harness ran; two appends
//! at once both land.
mod support;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use support::{NOW, TestResult, World, world};
use writfold_kb::guard::check::{Args, run as check};
use writfold_kb::guard::{ledger, record};
use writfold_kb::hook::{HookEnv, run};

const LOOKUP: &str = "schema = \"writfold-guard-rule/1\"\nid = \"lookup\"\nevent = \"pre-tool-use\"\ncommands = [\"rg\"]\nrequire = [\"saw:shell:writfold kb find\"]\naction = \"deny\"\ndescription = \"ask the KB before a broad search\"\n";
const SKILL: &str = "schema = \"writfold-guard-rule/1\"\nid = \"diagrams\"\nevent = \"pre-tool-use\"\ntools = [\"Write\"]\nrequire = [\"saw:skill:diagrams\"]\naction = \"deny\"\n";
const GATES: &str = "schema = \"writfold-guard-rule/1\"\nid = \"commit\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"gates.met\"]\naction = \"deny\"\n";
const SHELL_ONLY: &str = "schema = \"writfold-harness/1\"\nid = \"other\"\nsession = \"sessionId\"\ntool = \"toolName\"\ninput = \"args\"\nshell = [\"bash: command\"]\nfile_write = [\"edit: path\"]\nreports = [\"shell\", \"file.write\"]\n";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    }
}

fn event(w: &World, name: &str, tool: &str, input: Value, agent: Option<&str>) -> String {
    let mut e = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": name, "tool_name": tool, "tool_input": input});
    if let Some(agent) = agent {
        e["agent_id"] = agent.into();
        e["agent_type"] = "worker".into();
    }
    e.to_string()
}

/// The hook's answer to a call: the reason when it was refused.
fn ask(w: &World, tool: &str, input: Value, agent: Option<&str>) -> Option<String> {
    let out = run(
        "pre-tool-use",
        &event(w, "PreToolUse", tool, input, agent),
        &env(w),
    );
    let v: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    let decision = &v["hookSpecificOutput"]["permissionDecision"];
    (decision == "deny").then(|| v["hookSpecificOutput"]["permissionDecisionReason"].to_string())
}

fn ran(w: &World, tool: &str, input: Value, agent: Option<&str>) {
    run(
        "post-tool-use",
        &event(w, "PostToolUse", tool, input, agent),
        &env(w),
    );
}

fn ledger_path(w: &World) -> PathBuf {
    w.kb.join(".git/writfold/sessions/s1.jsonl")
}

fn lookup() -> TestResult<World> {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/lookup.toml"), LOOKUP)?;
    Ok(w)
}

#[test]
fn a_lookup_then_a_search_passes_and_a_search_first_is_refused() -> TestResult {
    let w = lookup()?;
    let refused = ask(&w, "Bash", json!({"command": "rg TODO"}), None).ok_or("not refused")?;
    assert!(
        refused.contains("the harness has not reported a shell command `writfold kb find`"),
        "{refused}"
    );
    assert!(
        refused.contains("next: run `writfold kb find`"),
        "{refused}"
    );
    ran(
        &w,
        "Bash",
        json!({"command": "cd x && writfold kb find thing"}),
        None,
    );
    assert_eq!(ask(&w, "Bash", json!({"command": "rg TODO"}), None), None);
    let text = std::fs::read_to_string(ledger_path(&w))?;
    assert_eq!(text.lines().count(), 1);
    assert!(text.contains("\"schema\":\"writfold-session-event/1\""));
    Ok(())
}

#[test]
fn a_cut_between_or_another_actor_is_refused() -> TestResult {
    let w = lookup()?;
    ran(
        &w,
        "Bash",
        json!({"command": "writfold kb find thing"}),
        None,
    );
    assert!(ask(&w, "Bash", json!({"command": "rg x"}), Some("w1")).is_some());
    let compact = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "PreCompact", "trigger": "auto"});
    run("pre-compact", &compact.to_string(), &env(&w));
    assert!(ask(&w, "Bash", json!({"command": "rg x"}), None).is_some());
    Ok(())
}

#[test]
fn a_torn_line_reads_unknown_not_unmet() -> TestResult {
    let w = lookup()?;
    ran(&w, "Bash", json!({"command": "ls"}), None);
    let mut text = std::fs::read_to_string(ledger_path(&w))?;
    text.push_str("{\"schema\":\"writfold-sess");
    std::fs::write(ledger_path(&w), text)?;
    let refused = ask(&w, "Bash", json!({"command": "rg x"}), None).ok_or("not refused")?;
    assert!(
        refused.contains("cannot tell whether the harness reported"),
        "{refused}"
    );
    assert!(refused.contains("its last line is incomplete"), "{refused}");
    Ok(())
}

#[test]
fn a_kind_the_binding_does_not_report_is_unknown() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/diagrams.toml"), SKILL)?;
    put(&w.kb.join(".writfold/harness/other.toml"), SHELL_ONLY)?;
    let e = json!({"sessionId": "s1", "toolName": "Write", "args": {"file_path": "a.svg"},
        "cwd": w.code.display().to_string()});
    let args = Args {
        from_event: Some(e.to_string()),
        harness: Some("other".into()),
        json: true,
        ..Args::default()
    };
    let out = check(&args, &env(&w));
    assert_eq!(out.exit, 3, "{}", out.stdout);
    assert!(
        out.stdout.contains("it does not report skill events"),
        "{}",
        out.stdout
    );
    Ok(())
}

#[test]
fn with_no_saw_rule_nothing_is_written() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/commit.toml"), GATES)?;
    ran(
        &w,
        "Bash",
        json!({"command": "writfold kb find thing"}),
        None,
    );
    assert!(!w.kb.join(".git/writfold/sessions").exists());
    Ok(())
}

#[test]
fn guard_record_writes_what_another_harness_ran() -> TestResult {
    let w = lookup()?;
    let flags = |kind: &str, command: &str| Args {
        kind: Some(kind.into()),
        command: Some(command.into()),
        session: Some("s1".into()),
        cwd: Some(w.code.display().to_string()),
        ..Args::default()
    };
    let rec = record::run(&flags("shell", "writfold kb find thing"), &env(&w));
    assert_eq!(rec.exit, 0, "{}", rec.stderr);
    assert!(rec.stdout.starts_with("recorded: shell"), "{}", rec.stdout);
    let judged = check(&flags("shell", "rg x"), &env(&w));
    assert_eq!(judged.exit, 0, "{}", judged.stdout);
    let cut = Args {
        cut: true,
        ..flags("shell", "x")
    };
    assert_eq!(record::run(&cut, &env(&w)).exit, 0);
    assert_eq!(check(&flags("shell", "rg x"), &env(&w)).exit, 3);
    Ok(())
}

#[test]
fn two_appends_at_once_both_land() -> TestResult {
    let w = world(&[])?;
    let path = ledger_path(&w);
    let line = ledger::cut("s1", NOW, "compact", "test");
    std::thread::scope(|s| {
        for _ in 0..2 {
            s.spawn(|| {
                for _ in 0..200 {
                    let _ = ledger::append(&path, &line);
                }
            });
        }
    });
    let read = ledger::read(&path);
    assert_eq!(read.state, ledger::State::Whole);
    assert_eq!(read.lines.len(), 400);
    Ok(())
}
