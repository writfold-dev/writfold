//! A spawn waits for a prepared invocation (#250): a `pre-tool-use` rule
//! with `spawns = ["reviewer"]` judges only a spawn of that agent type,
//! and `require = ["invocation.prepared:reviewer"]` is met once the
//! current run holds an invocation of that profile with no report.
#[path = "plan_deliver/helpers.rs"]
mod helpers;
mod support;

mod agent_support;

use agent_support::{prepare, setup, use_plan};
use helpers::{RUN, put, set};
use serde_json::{Value, json};
use support::{NOW, TestResult, World};
use writfold_kb::hook::{HookEnv, run};

const RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"review\"\nevent = \"pre-tool-use\"\nspawns = [\"reviewer\"]\nrequire = [\"invocation.prepared:reviewer\"]\naction = \"deny\"\n";

fn spawn(w: &World, kind: &str) -> (String, String) {
    let e = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": "Task",
        "tool_input": {"subagent_type": kind, "prompt": "review"}});
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    };
    let out = run("pre-tool-use", &e.to_string(), &env);
    let v: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    let decision = v["hookSpecificOutput"]["permissionDecision"]
        .as_str()
        .unwrap_or("pass")
        .to_owned();
    let reason = v["hookSpecificOutput"]["permissionDecisionReason"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    (decision, reason)
}

#[test]
fn a_reviewer_spawn_waits_for_its_prepared_invocation() -> TestResult {
    let w = setup()?;
    set(&w, "change")?;
    use_plan(&w, "claims-review")?;
    writfold_kb::runs::set_current(&w.kb.join(".git/writfold"), RUN)?;
    put(&w, ".writfold/guards/review.toml", RULE)?;
    let (decision, reason) = spawn(&w, "reviewer");
    assert_eq!(decision, "deny", "{reason}");
    assert!(
        reason.contains("next: writfold kb agent prepare reviewer"),
        "{reason}"
    );
    assert_eq!(
        spawn(&w, "worker").0,
        "pass",
        "another agent type is not judged"
    );
    let (text, exit) = prepare(&w, "pkg")?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(
        spawn(&w, "reviewer").0,
        "pass",
        "a prepared invocation meets it"
    );
    Ok(())
}
