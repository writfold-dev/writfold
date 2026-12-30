//! `require = ["never"]` (#247): a matched rule always takes its action,
//! the constant fact `Unmet` under L4 (`Calculus.no_never_passes`). It
//! makes "approval by a person" writable: an `ask` rule on
//! `writfold kb gate waive` asks every time; with `agents` it says "this
//! call is not for these actors". Refused on a stop rule; audit mode logs
//! and never decides; a bare deny is warned.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, ready};
use writfold_kb::guard::rule_check;
use writfold_kb::hook::{HookEnv, run};
use writfold_kb::shell::Tail;

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

/// The words without their options, as the program's parser would give the
/// verb and its positionals for the lines here.
fn split(tail: &[String]) -> Tail {
    let words = tail.iter().take_while(|word| !word.starts_with('-'));
    Tail::Split(words.cloned().collect())
}

fn rule(w: &World, body: &str) -> TestResult {
    writfold_kb::shell::read_by(split);
    let text = format!(
        "schema = \"writfold-guard-rule/1\"\nid = \"approve\"\nevent = \"pre-tool-use\"\ncommands = [\"writfold kb gate waive\"]\nrequire = [\"never\"]\n{body}"
    );
    put(&w.kb.join(".writfold/guards/approve.toml"), &text)
}

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    }
}

/// The hook's decision for a waive, by `agent` (`None`: the main conversation).
fn decision(w: &World, command: &str, agent: Option<&str>) -> String {
    let mut e = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": "Bash",
        "tool_input": {"command": command}});
    if let Some(kind) = agent {
        e["agent_id"] = "a-1".into();
        e["agent_type"] = kind.into();
    }
    let out = run("pre-tool-use", &e.to_string(), &env(w));
    let v: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    v["hookSpecificOutput"]["permissionDecision"]
        .as_str()
        .unwrap_or("pass")
        .to_owned()
}

const WAIVE: &str = "writfold kb gate waive unit --reason flaky --by tarek";

#[test]
fn an_ask_rule_on_never_asks_every_time() -> TestResult {
    let w = ready()?;
    rule(&w, "action = \"ask\"\n")?;
    assert_eq!(decision(&w, WAIVE, None), "ask");
    assert_eq!(decision(&w, WAIVE, None), "ask", "and again");
    assert_eq!(
        decision(&w, "writfold kb gate status", None),
        "pass",
        "only matched calls"
    );
    Ok(())
}

#[test]
fn agents_narrow_it_to_every_actor_but_one() -> TestResult {
    let w = ready()?;
    rule(&w, "action = \"deny\"\nagents = [\"*\", \"!reviewer\"]\n")?;
    assert_eq!(decision(&w, WAIVE, Some("reviewer")), "pass");
    assert_eq!(decision(&w, WAIVE, Some("implementer")), "deny");
    Ok(())
}

#[test]
fn audit_mode_logs_and_never_decides() -> TestResult {
    let w = ready()?;
    rule(
        &w,
        "action = \"deny\"\nmode = \"audit\"\naudit_until = \"2099-12-31\"\n",
    )?;
    assert_eq!(decision(&w, WAIVE, None), "pass");
    Ok(())
}

#[test]
fn a_stop_rule_cannot_require_never_and_a_bare_deny_is_warned() {
    let stop =
        "schema = \"writfold-guard-rule/1\"\nid = \"s\"\nevent = \"stop\"\nrequire = [\"never\"]\n";
    let refused = rule_check::check(stop, "s", ".writfold/guards/s.toml").err();
    let codes: Vec<String> = refused
        .map(|r| r.diagnostics.iter().map(|d| d.code.to_string()).collect())
        .unwrap_or_default();
    assert!(codes.iter().any(|c| c == "value.unmeetable"), "{codes:?}");
    let bare = "schema = \"writfold-guard-rule/1\"\nid = \"d\"\nevent = \"pre-tool-use\"\ncommands = [\"git push\"]\nrequire = [\"never\"]\naction = \"deny\"\n";
    let checked = rule_check::check(bare, "d", ".writfold/guards/d.toml");
    assert!(checked.is_ok(), "a warning does not refuse the rule");
}

#[test]
fn kb_lint_warns_a_bare_never_deny() -> TestResult {
    let w = ready()?;
    put(
        &w.kb.join(".writfold/guards/d.toml"),
        "schema = \"writfold-guard-rule/1\"\nid = \"d\"\nevent = \"pre-tool-use\"\ncommands = [\"git push\"]\nrequire = [\"never\"]\naction = \"deny\"\n",
    )?;
    let mut request = w.request(writfold_kb::Verb::Lint {
        paths: Vec::new(),
        repo: None,
        records: false,
        deny_warnings: false,
        rename: None,
    });
    request.json = true;
    let output = writfold_kb::run(&request)?;
    assert!(
        output.text.contains("policy.always-deny"),
        "{}",
        output.text
    );
    Ok(())
}
