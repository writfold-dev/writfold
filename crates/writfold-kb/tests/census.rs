//! The census of sites (#716, RFC 2026-12-19-site-census): every hook site
//! leaves a mark; a session's missing marks are holes, reported by
//! `kb check`, `guard status` and the next session's start; a doubt is not a
//! hole; nothing is written where no guard rule applies.
mod support;

use serde_json::json;
use std::path::Path;
use support::{NOW, TestResult, World, indexed, world};
use writfold_kb::hook::{HookEnv, run};

const SKILL: &str = "schema = \"writfold-guard-rule/1\"\nid = \"skills\"\nevent = \"pre-tool-use\"\ntools = [\"Skill\"]\nrequire = [\"run.current\"]\naction = \"deny\"\n";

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

fn fire(w: &World, session: &str, event: &str, name: &str, tool: &str) {
    let e = json!({"session_id": session, "cwd": w.code.display().to_string(),
        "hook_event_name": name, "tool_name": tool, "tool_input": {}, "source": "startup",
        "stop_hook_active": false});
    run(event, &e.to_string(), &env(w));
}

fn marks(w: &World, session: &str) -> TestResult<String> {
    Ok(std::fs::read_to_string(
        w.kb.join(format!(".git/writfold/seen/{session}.seen")),
    )?)
}

fn ruled() -> TestResult<World> {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/skills.toml"), SKILL)?;
    indexed(&w)?;
    Ok(w)
}

fn check_parts(w: &World, session: &str) -> TestResult<Vec<(String, u8)>> {
    let mut ws = writfold_kb::workspace::discover(Some(&w.kb), &w.code)?;
    ws.seat.session = Some(session.into());
    Ok(writfold_kb::check::census(&ws, NOW + 3600)
        .into_iter()
        .filter_map(|p| p.outcome)
        .collect())
}

#[test]
fn each_site_leaves_a_mark_with_the_pre_decision() -> TestResult {
    let w = ruled()?;
    fire(&w, "s1", "session-start", "SessionStart", "");
    fire(&w, "s1", "pre-tool-use", "PreToolUse", "Bash");
    fire(&w, "s1", "post-tool-use", "PostToolUse", "Bash");
    fire(&w, "s1", "stop", "Stop", "");
    assert_eq!(
        marks(&w, "s1")?,
        "site session-start\npre Bash pass\npost Bash\nsite stop\n"
    );
    assert!(check_parts(&w, "s1")?.is_empty());
    Ok(())
}

#[test]
fn a_session_with_a_missing_site_reports_the_hole_and_exits_2() -> TestResult {
    let w = ruled()?;
    // No session-start, and a call that ran without a pre mark.
    fire(&w, "s1", "post-tool-use", "PostToolUse", "WebFetch");
    let parts = check_parts(&w, "s1")?;
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].1, 2);
    assert!(
        parts[0].0.contains("site session-start") && parts[0].0.contains("pre WebFetch"),
        "{}",
        parts[0].0
    );
    Ok(())
}

#[test]
fn passed_pre_marks_a_stop_and_no_post_is_a_doubt_not_a_hole() -> TestResult {
    let w = ruled()?;
    fire(&w, "s1", "session-start", "SessionStart", "");
    fire(&w, "s1", "pre-tool-use", "PreToolUse", "Bash");
    fire(&w, "s1", "stop", "Stop", "");
    let parts = check_parts(&w, "s1")?;
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].1, 0, "{}", parts[0].0);
    assert!(parts[0].0.contains("no PostToolUse mark"), "{}", parts[0].0);
    Ok(())
}

#[test]
fn the_next_session_start_says_when_the_previous_session_left_a_hole() -> TestResult {
    let w = ruled()?;
    fire(&w, "old", "post-tool-use", "PostToolUse", "Bash");
    let ws = writfold_kb::workspace::discover(Some(&w.kb), &w.code)?;
    let said = writfold_kb::guard::census::previous(&ws, Some("new"), NOW + 3600)
        .ok_or("no line for a session with a hole")?;
    assert!(said.contains("previous session (old)"), "{said}");
    let clean = ruled()?;
    fire(&clean, "old", "session-start", "SessionStart", "");
    let ws = writfold_kb::workspace::discover(Some(&clean.kb), &clean.code)?;
    assert_eq!(
        writfold_kb::guard::census::previous(&ws, Some("new"), NOW + 3600),
        None
    );
    Ok(())
}

#[test]
fn guard_status_flags_the_current_session_s_hole() -> TestResult {
    use writfold_kb::Verb;
    use writfold_kb::guard::GuardVerb;
    let w = ruled()?;
    fire(&w, "s1", "post-tool-use", "PostToolUse", "Bash");
    let mut request = w.request(Verb::Guard(GuardVerb::Status));
    request.cwd = w.code.clone();
    request.json = true;
    let mut ws = writfold_kb::workspace::discover(Some(&w.kb), &w.code)?;
    ws.seat.session = Some("s1".into());
    let out = writfold_kb::guard::status::execute(&ws, &request.place(), NOW + 3600)?;
    assert!(out.text.contains("!hole"), "{}", out.text);
    assert_eq!(out.exit, 2);
    Ok(())
}

#[test]
fn nothing_is_written_where_no_guard_rule_applies() -> TestResult {
    let w = world(&[])?;
    indexed(&w)?;
    fire(&w, "s1", "session-start", "SessionStart", "");
    fire(&w, "s1", "stop", "Stop", "");
    assert!(!w.kb.join(".git/writfold/seen/s1.seen").exists());
    Ok(())
}
