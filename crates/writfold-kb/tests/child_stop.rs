//! A child's start and stop (#720, RFC 2026-12-19-child-start-and-stop):
//! a stop rule without `agents` judges the main agent's stop only; with
//! `agents` it judges the stops of the actors named; a child's turn is
//! continued at most `limit` times and two children's counts are apart; a
//! child with no type told keeps a rule that names types; the start says
//! what the child's calls will owe and says nothing when no rule can refuse.
mod support;

use serde_json::{Value, json};
use support::{NOW, TestResult, World, ready};
use writfold_kb::hook::{HookEnv, run};

const WORKER: &str = "schema = \"writfold-guard-rule/1\"\nid = \"worker-clean\"\nevent = \"stop\"\nagents = [\"worker\"]\nrequire = [\"saw:shell:cargo test\"]\naction = \"block\"\nlimit = 2\n";
const MAIN: &str = "schema = \"writfold-guard-rule/1\"\nid = \"main-clean\"\nevent = \"stop\"\nrequire = [\"saw:shell:cargo fmt\"]\naction = \"block\"\nlimit = 1\n";
const PRE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"lookup\"\nevent = \"pre-tool-use\"\ncommands = [\"rg\"]\nrequire = [\"saw:shell:writfold kb find\"]\naction = \"deny\"\ndescription = \"look the name up first\"\n";

fn ruled(rules: &[(&str, &str)]) -> TestResult<World> {
    let w = ready()?;
    for (id, text) in rules {
        let path = w.kb.join(format!(".writfold/guards/{id}.toml"));
        std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
        std::fs::write(path, text)?;
    }
    Ok(w)
}

fn fire(w: &World, event: &str, extra: Value) -> Value {
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    };
    let mut e = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "last_assistant_message": "done"});
    for (k, v) in extra.as_object().into_iter().flatten() {
        e[k] = v.clone();
    }
    let out = run(event, &e.to_string(), &env);
    serde_json::from_str(&out.stdout).unwrap_or(Value::Null)
}

fn child(id: &str, kind: &str, active: bool) -> Value {
    json!({"agent_id": id, "agent_type": kind, "stop_hook_active": active})
}

#[test]
fn a_childs_stop_is_blocked_and_bounded_and_counts_are_apart() -> TestResult {
    let w = ruled(&[("worker-clean", WORKER)])?;
    let a1 = fire(&w, "subagent-stop", child("a", "worker", false));
    assert_eq!(a1["decision"], "block", "{a1}");
    // A second child spends nothing of the first's.
    let b1 = fire(&w, "subagent-stop", child("b", "worker", false));
    assert_eq!(b1["decision"], "block", "{b1}");
    let a2 = fire(&w, "subagent-stop", child("a", "worker", true));
    assert_eq!(a2["decision"], "block", "{a2}");
    let a3 = fire(&w, "subagent-stop", child("a", "worker", true));
    assert!(a3["decision"].is_null(), "limit 2 is spent: {a3}");
    let b2 = fire(&w, "subagent-stop", child("b", "worker", true));
    assert_eq!(b2["decision"], "block", "b has spent one only: {b2}");
    // The main agent's count is another again.
    let main = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert!(
        main["decision"].is_null(),
        "no agents: main only is judged, and this rule names worker: {main}"
    );
    Ok(())
}

#[test]
fn a_rule_without_agents_is_not_read_at_a_childs_stop_and_main_is_unchanged() -> TestResult {
    let w = ruled(&[("main-clean", MAIN), ("worker-clean", WORKER)])?;
    let c = fire(&w, "subagent-stop", child("a", "reviewer", false));
    assert!(c["decision"].is_null(), "{c}");
    let m = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert_eq!(m["decision"], "block", "{m}");
    assert!(
        m["reason"]
            .as_str()
            .is_some_and(|r| r.contains("cargo fmt")),
        "{m}"
    );
    Ok(())
}

#[test]
fn a_child_with_no_type_told_keeps_a_rule_that_names_types() -> TestResult {
    let w = ruled(&[("worker-clean", WORKER)])?;
    let c = fire(
        &w,
        "subagent-stop",
        json!({"agent_id": "x", "stop_hook_active": false}),
    );
    assert_eq!(c["decision"], "block", "{c}");
    Ok(())
}

#[test]
fn the_start_names_what_the_childs_calls_owe_and_is_silent_when_nothing_can_refuse() -> TestResult {
    let w = ruled(&[("lookup", PRE)])?;
    let s = fire(
        &w,
        "subagent-start",
        json!({"agent_id": "a", "agent_type": "worker"}),
    );
    let text = s["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .ok_or("no context")?;
    assert!(
        text.contains("lookup") && text.contains("next: look the name up first"),
        "{text}"
    );
    assert_eq!(s["hookSpecificOutput"]["hookEventName"], "SubagentStart");
    let none = ruled(&[("worker-clean", WORKER)])?;
    let s = fire(
        &none,
        "subagent-start",
        json!({"agent_id": "a", "agent_type": "worker"}),
    );
    assert!(s.is_null(), "{s}");
    Ok(())
}

#[test]
fn both_sites_are_marks_of_the_census() -> TestResult {
    let w = ruled(&[("lookup", PRE)])?;
    fire(
        &w,
        "subagent-start",
        json!({"agent_id": "a", "agent_type": "worker"}),
    );
    let marks = std::fs::read_to_string(w.kb.join(".git/writfold/seen/s1.seen"))?;
    assert!(marks.contains("site subagent-start"), "{marks}");
    fire(&w, "subagent-stop", child("a", "worker", false));
    let marks = std::fs::read_to_string(w.kb.join(".git/writfold/seen/s1.seen"))?;
    assert!(marks.contains("site subagent-stop"), "{marks}");
    Ok(())
}

#[test]
fn lint_warns_a_whole_turn_requirement_on_a_childs_stop() -> TestResult {
    let w = ruled(&[("worker-clean", WORKER)])?;
    let lint = |w: &World| -> TestResult<String> {
        let mut request = w.request(writfold_kb::Verb::Lint {
            paths: Vec::new(),
            repo: None,
            records: false,
            deny_warnings: false,
            rename: None,
        });
        request.json = true;
        Ok(writfold_kb::run(&request)?.text)
    };
    assert!(!lint(&w)?.contains("rule.child-stop-run"));
    let whole = WORKER.replace("saw:shell:cargo test", "gates.met");
    std::fs::write(w.kb.join(".writfold/guards/worker-clean.toml"), &whole)?;
    assert!(lint(&w)?.contains("rule.child-stop-run"));
    let main_only = whole.replace("[\"worker\"]", "[\"main\"]");
    std::fs::write(w.kb.join(".writfold/guards/worker-clean.toml"), main_only)?;
    assert!(!lint(&w)?.contains("rule.child-stop-run"));
    Ok(())
}
