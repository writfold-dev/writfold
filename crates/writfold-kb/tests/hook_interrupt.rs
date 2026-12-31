//! #1207: Claude Code's `Interrupt` hook (`reason: "rewind"`) writes a
//! `rewind` cut line with no prompt number so pre-rewind `saw:file.read:`
//! credit no longer satisfies `saw_since = "cut"`, while non-rewind
//! interrupts keep existing credit.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, ready};
use writfold_kb::hook::{HookEnv, HookOutput, run};

const RULE_CUT: &str = r#"schema = "writfold-guard-rule/1"
id = "guide"
event = "pre-tool-use"
tools = ["Write"]
require = ["saw:file.read:GUIDE.md"]
saw_since = "cut"
action = "deny"
"#;

const RULE_SESSION: &str = r#"schema = "writfold-guard-rule/1"
id = "guide"
event = "pre-tool-use"
tools = ["Write"]
require = ["saw:file.read:GUIDE.md"]
saw_since = "session"
action = "deny"
"#;

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    }
}

fn setup(rule_toml: &str) -> TestResult<World> {
    let w = ready()?;
    std::fs::write(w.code.join("GUIDE.md"), "# Guide\nRead carefully.\n")?;
    let path = w.kb.join(".writfold/guards/guide.toml");
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    std::fs::write(path, rule_toml)?;
    Ok(w)
}

fn read_guide(w: &World, session: &str) {
    let guide = w.code.join("GUIDE.md").display().to_string();
    let payload = json!({
        "session_id": session,
        "cwd": w.code.display().to_string(),
        "hook_event_name": "PostToolUse",
        "tool_name": "Read",
        "tool_input": { "file_path": guide },
        "tool_response": { "type": "text" }
    });
    let out = run("post-tool-use", &payload.to_string(), &env(w));
    assert!(
        out.stderr.is_empty(),
        "post-tool-use stderr: {}",
        out.stderr
    );
}

fn interrupt(w: &World, session: &str, reason: Option<&str>) -> HookOutput {
    let mut payload = json!({
        "session_id": session,
        "cwd": w.code.display().to_string(),
        "hook_event_name": "Interrupt"
    });
    if let (Some(r), Some(obj)) = (reason, payload.as_object_mut()) {
        obj.insert("reason".into(), Value::String(r.to_owned()));
    }
    run("interrupt", &payload.to_string(), &env(w))
}

fn try_write(w: &World, session: &str) -> Option<String> {
    let payload = json!({
        "session_id": session,
        "cwd": w.code.display().to_string(),
        "hook_event_name": "PreToolUse",
        "tool_name": "Write",
        "tool_input": {
            "file_path": w.code.join("NOTES.md").display().to_string(),
            "content": "updated"
        }
    });
    let out = run("pre-tool-use", &payload.to_string(), &env(w));
    let v: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    (v["hookSpecificOutput"]["permissionDecision"] == "deny")
        .then(|| v["hookSpecificOutput"]["permissionDecisionReason"].to_string())
}

#[test]
fn interrupt_rewind_clears_saw_file_read_credit_and_reread_restores_it() -> TestResult {
    let w = setup(RULE_CUT)?;
    let session = "s-rewind";

    // Before reading, Write is denied.
    assert!(try_write(&w, session).is_some());

    // After reading GUIDE.md, Write is allowed.
    read_guide(&w, session);
    assert_eq!(try_write(&w, session), None);

    // Interrupt with reason "rewind" appends a rewind cut line with no mark.
    let out = interrupt(&w, session, Some("rewind"));
    assert_eq!(out, HookOutput::default());

    let ledger_path = w.kb.join(format!(".git/writfold/sessions/{session}.jsonl"));
    let text = std::fs::read_to_string(&ledger_path)?;
    let lines: Vec<Value> = text
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    let last = lines.last().ok_or("expected ledger lines")?;
    assert_eq!(last["event"], "cut");
    assert_eq!(last["why"], "rewind");
    assert_eq!(last["via"], "hook:claude-code");
    assert!(last.get("mark").is_none() && last.get("prompt").is_none());

    // Pre-rewind read credit no longer satisfies saw_since = "cut".
    let refused = try_write(&w, session).ok_or("expected denial after rewind interrupt")?;
    assert!(refused.contains("GUIDE.md"), "{refused}");

    // Reading GUIDE.md again after the rewind restores credit.
    read_guide(&w, session);
    assert_eq!(try_write(&w, session), None);
    Ok(())
}

#[test]
fn non_rewind_interrupt_writes_nothing_and_keeps_credit() -> TestResult {
    let w = setup(RULE_CUT)?;
    let session = "s-cancel";

    read_guide(&w, session);
    assert_eq!(try_write(&w, session), None);

    let ledger_path = w.kb.join(format!(".git/writfold/sessions/{session}.jsonl"));
    let before = std::fs::read_to_string(&ledger_path)?;

    for reason in [Some("user_cancel"), Some("escape"), Some("timeout"), None] {
        let out = interrupt(&w, session, reason);
        assert_eq!(out, HookOutput::default());
        assert_eq!(std::fs::read_to_string(&ledger_path)?, before);
        assert_eq!(try_write(&w, session), None);
    }
    Ok(())
}

#[test]
fn interrupt_rewind_without_ledger_is_noop_and_session_scope_survives_rewind() -> TestResult {
    // Without an existing ledger, rewind interrupt writes no file.
    let w_empty = setup(RULE_CUT)?;
    let out = interrupt(&w_empty, "s-none", Some("rewind"));
    assert_eq!(out, HookOutput::default());
    assert!(
        !w_empty
            .kb
            .join(".git/writfold/sessions/s-none.jsonl")
            .exists()
    );

    // saw_since = "session" keeps credit across a rewind cut.
    let w_sess = setup(RULE_SESSION)?;
    read_guide(&w_sess, "s-keep");
    assert_eq!(try_write(&w_sess, "s-keep"), None);
    assert_eq!(
        interrupt(&w_sess, "s-keep", Some("rewind")),
        HookOutput::default()
    );
    assert_eq!(try_write(&w_sess, "s-keep"), None);
    Ok(())
}
