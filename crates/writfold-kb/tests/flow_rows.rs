//! Flow rows (#721, RFC 2026-12-19-flows): `.writfold/flows/<id>.toml`
//! rows compile to guard rules judged beside the hand-written ones, under
//! the id `<flow>.<row>`; a row that owes nothing, names actors before a
//! call, audits without an end or says a key no row has is refused by
//! `kb lint`.
mod support;

use serde_json::{Value, json};
use support::{NOW, TestResult, World, world};
use writfold_kb::hook::{HookEnv, run};

const FLOW: &str = "schema = \"writfold-flow/1\"\nid = \"change\"\ntitle = \"A change\"\n\n[[before]]\nid = \"push\"\ncommands = [\"git push\"]\nrequire = [\"run.current\"]\nsay = \"Nothing is pushed without a run.\"\n\n[[stop]]\nid = \"settle\"\nrequire = [\"saw:shell:cargo test\"]\nlimit = 1\n";

fn put(w: &World, text: &str) -> TestResult {
    let path = w.kb.join(".writfold/flows/change.toml");
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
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

fn lint(w: &World) -> TestResult<String> {
    let mut request = w.request(writfold_kb::Verb::Lint {
        paths: Vec::new(),
        repo: None,
        records: false,
        deny_warnings: false,
    });
    request.json = true;
    Ok(writfold_kb::run(&request)?.text)
}

#[test]
fn a_before_row_refuses_under_its_flows_id_and_a_stop_row_blocks() -> TestResult {
    let w = world(&[])?;
    put(&w, FLOW)?;
    let out = fire(
        &w,
        "pre-tool-use",
        json!({"tool_name": "Bash", "tool_input": {"command": "git push"}}),
    );
    let decision = &out["hookSpecificOutput"];
    assert_eq!(decision["permissionDecision"], "deny", "{out}");
    let why = decision["permissionDecisionReason"].as_str().unwrap_or("");
    assert!(why.contains("change.push"), "{why}");
    assert!(why.contains("Nothing is pushed without a run."), "{why}");
    let stop = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert_eq!(stop["decision"], "block", "{stop}");
    assert!(
        stop["reason"]
            .as_str()
            .is_some_and(|r| r.contains("change.settle")),
        "{stop}"
    );
    Ok(())
}

#[test]
fn a_clean_flow_lints_clean_and_each_refusal_is_reported() -> TestResult {
    let w = world(&[])?;
    put(&w, FLOW)?;
    let clean = lint(&w)?;
    assert!(!clean.contains("flow."), "{clean}");
    let bad = |text: &str, code: &str| -> TestResult {
        put(&w, text)?;
        let said = lint(&w)?;
        assert!(said.contains(code), "{code}: {said}");
        Ok(())
    };
    let head = "schema = \"writfold-flow/1\"\nid = \"change\"\n\n";
    bad(
        &format!("{head}[[before]]\nid = \"a\"\ncommands = [\"git push\"]\n"),
        "flow.row-empty",
    )?;
    bad(
        &format!(
            "{head}[[before]]\nid = \"a\"\ncommands = [\"git push\"]\nrequire = [\"run.current\"]\nagents = [\"x\"]\n"
        ),
        "flow.row-agents",
    )?;
    bad(
        &format!(
            "{head}[[before]]\nid = \"a\"\ncommands = [\"git push\"]\nrequire = [\"run.current\"]\nmode = \"audit\"\n"
        ),
        "flow.row-audit",
    )?;
    bad(
        &format!(
            "{head}[[before]]\nid = \"a\"\ncommands = [\"git push\"]\nrequire = [\"run.current\"]\n[[stop]]\nid = \"a\"\nrequire = [\"run.current\"]\n"
        ),
        "flow.row-twice",
    )?;
    bad(
        &format!(
            "{head}[[before]]\nid = \"a\"\ncommands = [\"git push\"]\nrequire = [\"run.current\"]\nwarn = true\n"
        ),
        "not a flow row key",
    )?;
    bad(&format!("{head}[other]\nx = 1\n"), "not a flow table")?;
    Ok(())
}

fn policy(w: &World) -> TestResult<String> {
    Ok(writfold_kb::run(&w.request(writfold_kb::Verb::Policy))?.text)
}

fn identity(text: &str) -> String {
    let at = text.find("identity=").map_or(0, |i| i + 9);
    text[at..]
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_owned()
}

#[test]
fn a_flow_file_is_counted_and_moves_the_policy_identity() -> TestResult {
    let w = world(&["research-policy"])?;
    let plain = policy(&w)?;
    assert!(!plain.contains("flows="), "{plain}");
    put(&w, FLOW)?;
    let with = policy(&w)?;
    assert_ne!(identity(&plain), identity(&with), "{with}");
    assert!(with.contains("flows=1"), "{with}");
    put(&w, &FLOW.replace("limit = 1", "limit = 2"))?;
    assert_ne!(identity(&with), identity(&policy(&w)?));
    Ok(())
}

#[test]
fn a_required_flow_that_does_not_load_is_undefined_and_one_that_does_is_met() -> TestResult {
    let w = world(&[])?;
    let site = w.kb.join(".writfold/guards.toml");
    std::fs::create_dir_all(site.parent().ok_or("parent")?)?;
    std::fs::write(
        &site,
        "schema = \"writfold-guard-site/1\"\nrequired = [\"flow:change\"]\n",
    )?;
    assert!(lint(&w)?.contains("ref.undefined"));
    put(&w, FLOW)?;
    assert!(!lint(&w)?.contains("ref.undefined"), "{}", lint(&w)?);
    Ok(())
}
