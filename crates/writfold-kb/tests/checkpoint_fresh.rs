//! `checkpoint.fresh` (#474): a stop rule that blocks while a write or a
//! shell call since the last cut has no checkpoint after it. The decision
//! is the proved `checkpoint_fresh`; these tests drive it through the
//! hooks' ledger: a write blocks, a checkpoint covers, a cut forgets, a
//! ledger that cannot be read whole is never a pass, and the same rule
//! file is judged alike by `guard check`.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, world};
use writfold_kb::hook::{HookEnv, HookOutput, run};

const RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"covered\"\nevent = \"stop\"\nrequire = [\"checkpoint.fresh\"]\naction = \"block\"\nlimit = 1\n";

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

fn event(w: &World, name: &str, tool: &str, input: &Value) -> String {
    json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": name, "tool_name": tool, "tool_input": input, "trigger": "manual"})
    .to_string()
}

fn did(w: &World, tool: &str, input: &Value) {
    run(
        "post-tool-use",
        &event(w, "PostToolUse", tool, input),
        &env(w),
    );
}

fn stop(w: &World) -> TestResult<Option<String>> {
    let input = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "Stop", "stop_hook_active": false, "last_assistant_message": "Done."});
    let out: HookOutput = run("stop", &input.to_string(), &env(w));
    if out.stdout.is_empty() {
        return Ok(None);
    }
    let v: Value = serde_json::from_str(&out.stdout)?;
    Ok((v["decision"] == "block")
        .then(|| v["reason"].as_str().map(str::to_owned))
        .flatten())
}

fn write(w: &World) -> Value {
    json!({"file_path": w.code.join("src/a.rs").display().to_string(), "content": "x"})
}

#[test]
fn an_effect_blocks_a_checkpoint_covers_and_a_cut_forgets() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/covered.toml"), RULE)?;
    assert_eq!(stop(&w)?, None, "nothing was recorded");
    did(&w, "Write", &write(&w));
    let owed = stop(&w)?.ok_or("a write with no checkpoint blocks")?;
    assert!(owed.contains("next: writfold kb checkpoint"), "{owed}");
    did(
        &w,
        "Bash",
        &json!({"command": "writfold kb checkpoint --from-draft s1"}),
    );
    assert_eq!(stop(&w)?, None, "the checkpoint covers the write");
    did(&w, "Bash", &json!({"command": "git commit -m x"}));
    assert!(
        stop(&w)?.is_some(),
        "a command after the checkpoint is owed"
    );
    run(
        "pre-compact",
        &event(&w, "PreCompact", "", &json!({})),
        &env(&w),
    );
    assert_eq!(
        stop(&w)?,
        None,
        "an effect before the cut is no longer in context"
    );
    Ok(())
}

#[test]
fn a_ledger_that_cannot_be_read_whole_is_never_a_pass() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/covered.toml"), RULE)?;
    did(&w, "Bash", &json!({"command": "writfold kb checkpoint"}));
    assert_eq!(stop(&w)?, None);
    let ledger = w.kb.join(".git/writfold/sessions/s1.jsonl");
    let mut text = std::fs::read_to_string(&ledger)?;
    text.push_str("{\"schema\":");
    std::fs::write(&ledger, text)?;
    let doubt = stop(&w)?.ok_or("a torn ledger is unknown, and unknown blocks")?;
    assert!(doubt.contains("cannot tell"), "{doubt}");
    Ok(())
}
