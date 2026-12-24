//! Core under Claude Code (#477): the prompt-submit lookup, the tools no
//! guard hook saw, and one fixture session replayed through the hook and
//! through `guard check` with the same rule files.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, world};
use writfold_kb::guard::check::{Args, run as check};
use writfold_kb::hook::{HookEnv, HookOutput, prompt, run};

const SKILL: &str = "schema = \"writfold-guard-rule/1\"\nid = \"skills\"\nevent = \"pre-tool-use\"\ntools = [\"Skill\"]\nrequire = [\"run.current\"]\naction = \"deny\"\n";
const SPAWN: &str = "schema = \"writfold-guard-rule/1\"\nid = \"spawn\"\nevent = \"pre-tool-use\"\ntools = [\"Task\", \"Agent\"]\nrequire = [\"run.current\"]\naction = \"ask\"\n";
const READ: &str = "schema = \"writfold-guard-rule/1\"\nid = \"reads\"\nevent = \"pre-tool-use\"\ntools = [\"Read\"]\npaths = [\"**/secret/**\"]\nrequire = [\"run.current\"]\naction = \"deny\"\n";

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

fn event(w: &World, name: &str, tool: &str, input: Value) -> Value {
    json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": name, "tool_name": tool, "tool_input": input})
}

fn decision(out: &HookOutput) -> TestResult<String> {
    if out.stdout.is_empty() {
        return Ok("allow".into());
    }
    let v: Value = serde_json::from_str(&out.stdout)?;
    Ok(v["hookSpecificOutput"]["permissionDecision"]
        .as_str()
        .ok_or("no decision")?
        .into())
}

#[test]
fn a_session_replays_to_the_same_decisions_through_the_hook_and_guard_check() -> TestResult {
    let w = world(&[])?;
    for (name, text) in [("skills", SKILL), ("spawn", SPAWN), ("reads", READ)] {
        put(&w.kb.join(format!(".writfold/guards/{name}.toml")), text)?;
    }
    let session = [
        ("Skill", json!({"skill": "writfold:evaluate"})),
        ("Task", json!({"subagent_type": "reviewer"})),
        ("Agent", json!({"subagent_type": "reviewer"})),
        ("Read", json!({"file_path": "src/a.rs"})),
        ("Read", json!({"file_path": "secret/key.txt"})),
        ("WebFetch", json!({"url": "https://example.com"})),
    ];
    let mut decided = Vec::new();
    for (tool, input) in session {
        let e = event(&w, "PreToolUse", tool, input);
        let hooked = decision(&run("pre-tool-use", &e.to_string(), &env(&w)))?;
        let args = Args {
            from_event: Some(e.to_string()),
            json: true,
            ..Args::default()
        };
        let checked: Value = serde_json::from_str(&check(&args, &env(&w)).stdout)?;
        assert_eq!(checked["decision"], hooked.as_str(), "{tool}");
        decided.push(hooked);
    }
    assert!(decided.iter().any(|d| d == "deny"), "{decided:?}");
    assert!(decided.iter().any(|d| d == "ask"), "{decided:?}");
    assert!(decided.iter().any(|d| d == "allow"), "{decided:?}");
    Ok(())
}

#[test]
fn kb_check_names_a_tool_the_pre_hook_never_saw() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/guards/skills.toml"), SKILL)?;
    let session = |name: &str, tool: &str| {
        let e = event(&w, name, tool, json!({"url": "https://example.com"}));
        e.to_string()
    };
    // Bash reaches both hooks; WebFetch only PostToolUse, as the matcher has it.
    for (phase, name, tool) in [
        ("pre-tool-use", "PreToolUse", "Bash"),
        ("post-tool-use", "PostToolUse", "Bash"),
        ("post-tool-use", "PostToolUse", "WebFetch"),
    ] {
        run(phase, &session(name, tool), &env(&w));
    }
    let mut ws = writfold_kb::workspace::discover(Some(&w.kb), &w.code)?;
    ws.seat.session = Some("s1".into());
    let part = writfold_kb::check::unseen(&ws).ok_or("no hooks part")?;
    let (text, code) = part.outcome.ok_or("no outcome")?;
    assert_eq!(text, "tools no guard hook saw: WebFetch");
    assert_eq!(code, 2);
    Ok(())
}

#[test]
fn nothing_is_noted_where_no_guard_rule_applies() -> TestResult {
    let w = world(&[])?;
    let e = event(&w, "PostToolUse", "WebFetch", json!({}));
    run("post-tool-use", &e.to_string(), &env(&w));
    let mut ws = writfold_kb::workspace::discover(Some(&w.kb), &w.code)?;
    ws.seat.session = Some("s1".into());
    assert!(writfold_kb::check::unseen(&ws).is_none());
    Ok(())
}

fn context(w: &World, prompt: &str, limit: usize) -> TestResult<Option<String>> {
    let input = json!({"session_id": "s1", "prompt": prompt});
    let ws = writfold_kb::workspace::discover(Some(&w.kb), &w.code)?;
    let map = input.as_object().ok_or("object")?;
    let out = prompt::user_prompt_submit(&ws, map, &w.code, NOW, limit)?;
    if out.stdout.is_empty() {
        return Ok(None);
    }
    let v: Value = serde_json::from_str(&out.stdout)?;
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
    Ok(v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .map(str::to_owned))
}

/// The lookup keeps a wall-clock budget and says so when it cuts a lookup
/// short. The hook's budget (`hook::prompt::BUDGET`, 400 ms) is a promise
/// about a release build on an idle machine; a debug build on a busy one can
/// need longer for the same work. So these tests calibrate: they time one
/// lookup under a generous budget and then run it under four times what it
/// took (never less than the hook's own budget). The budget is still a
/// budget (a lookup that takes four times its own measured time is cut), and
/// `a_lookup_out_of_budget_says_so` checks the cut itself.
fn settled(w: &World, prompt: &str, limit: usize) -> TestResult<Option<String>> {
    let ws = writfold_kb::workspace::discover(Some(&w.kb), &w.code)?;
    let calibrate = std::time::Instant::now();
    let generous = std::time::Duration::from_secs(60);
    prompt::lookup_within(&ws, &w.code, NOW, (prompt, limit), generous);
    let budget = (calibrate.elapsed() * 4).max(prompt::BUDGET);
    let looked = prompt::lookup_within(&ws, &w.code, NOW, (prompt, limit), budget);
    Ok(looked.map(|l| l.context))
}

#[test]
fn a_lookup_out_of_budget_says_so() -> TestResult {
    let w = world(&[])?;
    // A hook builds no index (#1226, `hook_build.rs`).
    support::indexed(&w)?;
    let ws = writfold_kb::workspace::discover(Some(&w.kb), &w.code)?;
    let none = std::time::Duration::ZERO;
    let cut = prompt::lookup_within(&ws, &w.code, NOW, ("tell me about harbor", 5), none)
        .ok_or("no context")?;
    assert!(
        cut.context.contains("partial: the lookup was cut"),
        "{}",
        cut.context
    );
    assert!(cut.done.is_empty(), "{:?}", cut.done);
    Ok(())
}

#[test]
fn the_prompt_lookup_is_off_by_default() -> TestResult {
    let w = world(&[])?;
    let e = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "UserPromptSubmit", "prompt": "tell me about harbor"});
    let out = run("user-prompt-submit", &e.to_string(), &env(&w));
    assert_eq!(out.stdout, "");
    assert_eq!(context(&w, "tell me about harbor", 0)?, None);
    Ok(())
}

#[test]
fn the_prompt_lookup_marks_its_rows_and_says_when_it_finds_nothing() -> TestResult {
    let w = world(&[])?;
    support::indexed(&w)?;
    let found = settled(&w, "tell me about harbor and the ledger", 5)?.ok_or("no context")?;
    assert!(found.contains("lookup results"), "{found}");
    assert!(!found.contains("the KB has nothing"), "{found}");
    let none = settled(&w, "qqqqzzzz", 5)?.ok_or("no context")?;
    assert!(none.contains("the KB has nothing for: qqqqzzzz"), "{none}");
    assert_eq!(settled(&w, "ok go", 5)?, None);
    Ok(())
}
