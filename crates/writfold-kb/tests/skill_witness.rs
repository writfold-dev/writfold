//! `saw:skill:<id>` of a declared skill is witnessed by its bytes (#712,
//! RFC 2026-12-19-skill-load-witness): a load line carries the digest of the
//! declared instruction bytes, a stale or name-only load does not meet, a
//! partial read does not, a whole read does, a cut or another actor's load
//! does not. The decision is the proved `load_fact`.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, ready};
use writfold_kb::hook::{HookEnv, run};

const RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"rust-first\"\nevent = \"pre-tool-use\"\ntools = [\"Write\"]\nrequire = [\"saw:skill:rust\"]\naction = \"deny\"\n";
const DECL: &str =
    "schema = \"writfold-skill/1\"\nid = \"rust\"\ninstructions_file = \"docs/rust.md\"\n";
const TEXT: &str = "one\ntwo\nthree\nfour\n";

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

fn event(w: &World, name: &str, tool: &str, input: Value, agent: Option<&str>) -> Value {
    let mut e = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": name, "tool_name": tool, "tool_input": input});
    if let Some(agent) = agent {
        e["agent_id"] = agent.into();
        e["agent_type"] = "worker".into();
    }
    e
}

fn ask(w: &World, agent: Option<&str>) -> Option<String> {
    let e = event(
        w,
        "PreToolUse",
        "Write",
        json!({"file_path": "x.rs"}),
        agent,
    );
    let out = run("pre-tool-use", &e.to_string(), &env(w));
    let v: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    let d = &v["hookSpecificOutput"];
    (d["permissionDecision"] == "deny").then(|| d["permissionDecisionReason"].to_string())
}

fn ran(w: &World, tool: &str, input: Value, response: Option<Value>, agent: Option<&str>) {
    let mut e = event(w, "PostToolUse", tool, input, agent);
    if let Some(r) = response {
        e["tool_response"] = r;
    }
    run("post-tool-use", &e.to_string(), &env(w));
}

fn load(w: &World, agent: Option<&str>) {
    ran(w, "Skill", json!({"skill": "rust"}), None, agent);
}

fn read(w: &World, window: Option<(u64, u64, u64)>, agent: Option<&str>) {
    let file = w.kb.join("docs/rust.md").display().to_string();
    let response = Some(match window {
        Some((first, n, total)) => {
            json!({"type": "text", "file": {"startLine": first, "numLines": n, "totalLines": total}})
        }
        None => json!({"type": "text"}),
    });
    ran(w, "Read", json!({"file_path": file}), response, agent);
}

fn declared() -> TestResult<World> {
    let w = ready()?;
    put(&w.kb.join(".writfold/guards/rust-first.toml"), RULE)?;
    put(&w.kb.join(".writfold/skills/rust.toml"), DECL)?;
    put(&w.kb.join("docs/rust.md"), TEXT)?;
    Ok(w)
}

fn ledger(w: &World) -> TestResult<String> {
    Ok(std::fs::read_to_string(
        w.kb.join(".git/writfold/sessions/s1.jsonl"),
    )?)
}

#[test]
fn a_load_line_carries_the_digest_of_the_declared_bytes() -> TestResult {
    let w = declared()?;
    load(&w, None);
    let want = writfold_kb::guard::skill_decl::digest_of(TEXT.as_bytes());
    assert!(ledger(&w)?.contains(&want), "{}", ledger(&w)?);
    assert_eq!(ask(&w, None), None);
    Ok(())
}

#[test]
fn a_stale_load_does_not_meet() -> TestResult {
    let w = declared()?;
    load(&w, None);
    put(&w.kb.join("docs/rust.md"), "changed\n")?;
    let refused = ask(&w, None).ok_or("a stale load met")?;
    assert!(refused.contains("owed: skill rust at sha256:"), "{refused}");
    assert!(
        refused.contains("next: read docs/rust.md whole"),
        "{refused}"
    );
    load(&w, None);
    assert_eq!(ask(&w, None), None);
    Ok(())
}

#[test]
fn a_name_only_load_does_not_meet() -> TestResult {
    let w = declared()?;
    let line = json!({"schema": "writfold-session-event/1", "at": "2026-12-19T00:00:00Z",
        "session": "s1", "actor": "main", "actor_type": "main", "event": "post-tool",
        "kind": "skill", "tool": "Skill", "subject": "rust", "path": null,
        "digest": null, "via": "hook:claude-code"});
    put(
        &w.kb.join(".git/writfold/sessions/s1.jsonl"),
        &format!("{line}\n"),
    )?;
    let refused = ask(&w, None).ok_or("a name-only load met")?;
    assert!(refused.contains("owed: skill rust"), "{refused}");
    Ok(())
}

#[test]
fn a_partial_read_does_not_meet_and_a_whole_read_does() -> TestResult {
    let w = declared()?;
    read(&w, Some((1, 2, 4)), None);
    assert!(ask(&w, None).is_some(), "a partial read met");
    read(&w, Some((3, 2, 4)), None);
    assert_eq!(ask(&w, None), None, "the reads together reach the end");
    Ok(())
}

#[test]
fn a_whole_read_meets_for_a_child_with_no_skill_tool() -> TestResult {
    let w = declared()?;
    assert!(ask(&w, Some("c1")).is_some());
    read(&w, Some((1, 4, 4)), Some("c1"));
    assert_eq!(ask(&w, Some("c1")), None);
    Ok(())
}

#[test]
fn a_load_before_a_cut_does_not_meet_after_it() -> TestResult {
    let w = declared()?;
    load(&w, None);
    assert_eq!(ask(&w, None), None);
    let compact = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "PreCompact", "trigger": "auto"});
    run("pre-compact", &compact.to_string(), &env(&w));
    assert!(ask(&w, None).is_some());
    load(&w, None);
    assert_eq!(ask(&w, None), None);
    Ok(())
}

#[test]
fn one_actors_load_does_not_meet_for_another() -> TestResult {
    let w = declared()?;
    load(&w, None);
    assert!(ask(&w, Some("c1")).is_some());
    load(&w, Some("c1"));
    assert_eq!(ask(&w, Some("c1")), None);
    Ok(())
}

#[test]
fn an_undeclared_skill_is_still_judged_by_name() -> TestResult {
    let w = declared()?;
    std::fs::remove_file(w.kb.join(".writfold/skills/rust.toml"))?;
    assert!(ask(&w, None).is_some());
    load(&w, None);
    assert_eq!(ask(&w, None), None);
    Ok(())
}

fn lint(w: &World) -> TestResult<String> {
    let mut request = w.request(writfold_kb::Verb::Lint {
        paths: Vec::new(),
        repo: None,
        records: false,
        deny_warnings: false,
        rename: None,
    });
    request.json = true;
    Ok(writfold_kb::run(&request)?.text)
}

#[test]
fn lint_warns_a_skill_no_file_declares() -> TestResult {
    let w = declared()?;
    assert!(!lint(&w)?.contains("rule.skill-undeclared"));
    std::fs::remove_file(w.kb.join(".writfold/skills/rust.toml"))?;
    assert!(lint(&w)?.contains("rule.skill-undeclared"));
    Ok(())
}

#[test]
fn lint_refuses_a_host_skill_file_of_other_bytes() -> TestResult {
    let w = declared()?;
    put(&w.kb.join(".claude/skills/rust/SKILL.md"), TEXT)?;
    assert!(!lint(&w)?.contains("skill.two-texts"));
    put(&w.kb.join(".claude/skills/rust/SKILL.md"), "other\n")?;
    assert!(lint(&w)?.contains("skill.two-texts"));
    Ok(())
}

#[test]
fn guard_status_with_no_session_says_the_reason_once() -> TestResult {
    use writfold_kb::Verb;
    use writfold_kb::guard::GuardVerb;
    let w = declared()?;
    let mut request = w.request(Verb::Guard(GuardVerb::Status));
    request.cwd = w.code.clone();
    request.now = Some(NOW + 3600);
    request.json = true;
    let text = writfold_kb::run(&request)?.text;
    let said = "cannot tell whether the harness reported a load of the skill rust";
    assert_eq!(text.matches(said).count(), 1, "{text}");
    assert!(text.contains("no session is known"), "{text}");
    Ok(())
}
