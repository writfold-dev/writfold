//! The failed-call site and call ids on marks (#765, RFC
//! 2026-12-19-sites-whole): `PostToolUseFailure` leaves `fail <tool> <call>`
//! and no ledger line, so a failed call meets no `saw:`; marks that carry a
//! call id name their call's `pre`, so a refused call's `pre` cannot stand in
//! for another call's missing one; marks without ids read as before.
mod support;

use serde_json::json;
use support::{NOW, TestResult, World, indexed, world};
use writfold_kb::hook::{HookEnv, run};

const SAW: &str = "schema = \"writfold-guard-rule/1\"\nid = \"lookup\"\nevent = \"pre-tool-use\"\ncommands = [\"rg\"]\nrequire = [\"saw:shell:writfold kb find\"]\naction = \"deny\"\n";

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    }
}

fn fire(w: &World, event: &str, name: &str, call: Option<&str>, command: &str) -> String {
    let mut e = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": name, "tool_name": "Bash", "tool_input": {"command": command}});
    if let Some(call) = call {
        e["tool_use_id"] = call.into();
    }
    run(event, &e.to_string(), &env(w)).stdout
}

fn ruled() -> TestResult<World> {
    let w = world(&[])?;
    let path = w.kb.join(".writfold/guards/lookup.toml");
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, SAW)?;
    indexed(&w)?;
    Ok(w)
}

fn marks(w: &World) -> TestResult<String> {
    Ok(std::fs::read_to_string(
        w.kb.join(".git/writfold/seen/s1.seen"),
    )?)
}

fn holes(w: &World) -> TestResult<Vec<String>> {
    let text = marks(w)?;
    Ok(writfold_kb::guard::census::read("s1", &text).holes)
}

#[test]
fn a_failed_call_leaves_its_mark_and_no_ledger_line() -> TestResult {
    let w = ruled()?;
    fire(
        &w,
        "pre-tool-use",
        "PreToolUse",
        Some("c1"),
        "writfold kb find x",
    );
    fire(
        &w,
        "post-tool-use-failure",
        "PostToolUseFailure",
        Some("c1"),
        "writfold kb find x",
    );
    assert!(marks(&w)?.contains("fail Bash c1\n"), "{}", marks(&w)?);
    assert!(
        !w.kb.join(".git/writfold/sessions/s1.jsonl").exists(),
        "a failed call is no ledger line"
    );
    // The call failed, so `rg` is still owed the lookup.
    let out = fire(&w, "pre-tool-use", "PreToolUse", Some("c2"), "rg TODO");
    assert!(out.contains("deny"), "{out}");
    Ok(())
}

#[test]
fn a_refused_calls_pre_does_not_cover_another_calls_post() -> TestResult {
    let w = ruled()?;
    fire(&w, "session-start", "SessionStart", None, "");
    let refused = fire(&w, "pre-tool-use", "PreToolUse", Some("c1"), "rg TODO");
    assert!(refused.contains("deny"), "{refused}");
    // c2 ran with no pre mark at all (its hook did not run).
    fire(&w, "post-tool-use", "PostToolUse", Some("c2"), "ls");
    assert_eq!(holes(&w)?, ["pre Bash call c2"]);
    Ok(())
}

#[test]
fn marks_without_call_ids_read_as_before() -> TestResult {
    let w = ruled()?;
    fire(&w, "session-start", "SessionStart", None, "");
    fire(&w, "pre-tool-use", "PreToolUse", None, "writfold kb find x");
    fire(
        &w,
        "post-tool-use",
        "PostToolUse",
        None,
        "writfold kb find x",
    );
    assert!(holes(&w)?.is_empty());
    assert!(
        marks(&w)?.contains("pre Bash pass\npost Bash\n"),
        "{}",
        marks(&w)?
    );
    Ok(())
}
