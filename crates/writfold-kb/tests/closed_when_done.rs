//! `run.closed-when-done` (#399, RFC 2026-12-20-closed-when-done) at the
//! stop site: unmet only for the session's own open run whose plan is
//! finished and whose close would pass clean; met with no run, with a plan
//! that still owes work, when the close would be refused, and once the run
//! is closed; unknown for a run with no plan and no run policy. The lint
//! takes the word on a stop rule and refuses it on a pre-tool-use rule.
#[path = "guard_status/helpers.rs"]
mod helpers;
mod support;

use helpers::{RUN, UNIT, current, definition, put, rule};
use serde_json::{Value, json};
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::hook::{HookEnv, run};
use writfold_kb::plan::PlanVerb;
use writfold_kb::write::Write;
use writfold_kb::write::status::SetStatus;

const WORD: &str = "schema = \"writfold-guard-rule/1\"\nid = \"close-when-done\"\nevent = \"stop\"\nrequire = [\"run.closed-when-done\"]\naction = \"block\"\nlimit = 1\n";

fn ruled(plan: Option<&[&str]>) -> TestResult<World> {
    let w = world(&[])?;
    rule(&w.kb, "close-when-done", WORD)?;
    current(&w)?;
    if let Some(steps) = plan {
        let list: Vec<String> = steps.iter().map(|s| format!("  \"{s}\",\n")).collect();
        let text = format!(
            "schema = \"writfold-plan/1\"\nname = \"relies\"\nsteps = [\n{}]\n",
            list.concat()
        );
        put(&w.kb.join(".writfold/plans/relies.toml"), &text)?;
        let set = PlanVerb::Set {
            template: Some("relies".into()),
            from: None,
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
        };
        assert_eq!(w.run(&w.request(Verb::Plan(set)))?.1, 0);
    }
    Ok(w)
}

fn advance(w: &World) -> TestResult {
    let advance = PlanVerb::Advance {
        about: Vec::new(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    assert_eq!(w.run(&w.request(Verb::Plan(advance)))?.1, 0);
    Ok(())
}

fn stop(w: &World) -> Value {
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    };
    let e = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "hook_event_name": "Stop", "stop_hook_active": false,
        "last_assistant_message": "done"});
    serde_json::from_str(&run("stop", &e.to_string(), &env).stdout).unwrap_or(Value::Null)
}

fn reason(v: &Value) -> &str {
    v["reason"].as_str().unwrap_or("")
}

#[test]
fn a_finished_open_run_blocks_the_stop_and_names_the_close() -> TestResult {
    let w = ruled(Some(&["build:"]))?;
    let owing = stop(&w);
    assert!(owing["decision"].is_null(), "work is owed: {owing}");
    advance(&w)?;
    let out = stop(&w);
    assert_eq!(out["decision"], "block", "{out}");
    let why = reason(&out);
    assert!(
        why.contains(&format!(
            "run {RUN} finished its plan and is still open; next: writfold kb status {RUN} --set closed"
        )),
        "{why}"
    );
    Ok(())
}

#[test]
fn a_closed_run_and_no_run_are_met() -> TestResult {
    let w = ruled(Some(&["build:"]))?;
    advance(&w)?;
    let close = Verb::Write(Write::SetStatus(SetStatus {
        target: RUN.into(),
        state: "closed".into(),
        by: None,
        superseded_by: None,
        note: None,
        commit: None,
        evidence: None,
        run: None,
        repo: None,
        incomplete: false,
    }));
    assert_eq!(w.run(&w.request(close))?.1, 0);
    let out = stop(&w);
    assert!(out["decision"].is_null(), "{out}");
    let bare = world(&[])?;
    rule(&bare.kb, "close-when-done", WORD)?;
    assert!(stop(&bare)["decision"].is_null());
    Ok(())
}

#[test]
fn a_close_that_would_be_refused_is_not_asked_for() -> TestResult {
    let w = ruled(Some(&["build:"]))?;
    advance(&w)?;
    definition(&w, "unit", UNIT)?;
    put(
        &w.kb.join(".writfold/runs.toml"),
        "schema = \"writfold-run-policy/1\"\nclose_requires = [\"gate:unit\"]\n",
    )?;
    let out = stop(&w);
    assert!(out["decision"].is_null(), "{out}");
    Ok(())
}

#[test]
fn no_plan_and_no_run_policy_is_unknown_and_takes_the_action() -> TestResult {
    let w = ruled(None)?;
    let out = stop(&w);
    assert_eq!(out["decision"], "block", "{out}");
    assert!(reason(&out).contains("cannot tell whether"), "{out}");
    Ok(())
}

#[test]
fn lint_takes_the_word_on_a_stop_rule_only() {
    use writfold_kb::guard::rules::parse;
    let path = ".writfold/guards/close-when-done.toml";
    assert!(parse(WORD, "close-when-done", path).is_ok());
    let call = "schema = \"writfold-guard-rule/1\"\nid = \"close-when-done\"\nevent = \"pre-tool-use\"\ncommands = [\"git push\"]\nrequire = [\"run.closed-when-done\"]\naction = \"deny\"\n";
    assert!(parse(call, "close-when-done", path).is_err());
    let policy =
        "schema = \"writfold-run-policy/1\"\nclose_requires = [\"run.closed-when-done\"]\n";
    assert!(writfold_kb::runs::policy::parse_policy(policy).is_err());
}
