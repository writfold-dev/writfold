//! Isolate each requirement: a denial by one must not hide another's pass.
use super::helpers::{COMMIT, RUN, parity, put, row, rule};
use super::support::{NOW, TestResult, World};
use super::{call, complete, passing, truncate_revision};
use serde_json::{Value, json};
use writfold_kb::Verb;
use writfold_kb::guard::check::{self, Args};
use writfold_kb::hook::HookEnv;
use writfold_kb::write::Write;
use writfold_kb::write::status::SetStatus;

fn guard_check(w: &World, expected: &str, exit: u8) -> TestResult {
    let args = Args {
        kind: Some("shell".into()),
        command: Some("git commit -m x".into()),
        json: true,
        ..Args::default()
    };
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    };
    let out = check::run(&args, &env);
    assert_eq!(out.exit, exit, "{} {}", out.stdout, out.stderr);
    let answer: Value = serde_json::from_str(&out.stdout)?;
    assert_eq!(answer["decision"], expected, "{answer}");
    Ok(())
}

fn guard(w: World, require: &str) -> TestResult {
    let config = COMMIT.replace(r#"run.current", "gates.met"#, require);
    rule(&w.kb, "commit", &config)?;
    let allowed = parity(&w, "pass")?;
    let guard = row(&allowed, "commit")?;
    assert!(
        guard["text"].as_str().is_some_and(|s| s.contains(require)),
        "{guard}"
    );
    guard_check(&w, "allow", 0)?;
    truncate_revision(&w)?;
    let denied = parity(&w, "deny")?;
    let owes = &row(&denied, "commit")?["more"][0];
    assert_eq!(owes["flags"], json!(["unknown"]), "{owes}");
    guard_check(&w, "deny", 3)
}

#[test]
fn named_gate_is_unknown() -> TestResult {
    guard(complete()?, "gate:unit")
}

#[test]
fn gates_met_is_unknown() -> TestResult {
    guard(complete()?, "gates.met")
}

#[test]
fn plan_fresh_is_unknown() -> TestResult {
    guard(complete()?, "plan.fresh")
}

#[test]
fn step_met_is_unknown() -> TestResult {
    guard(passing()?, "step.met")
}

#[test]
fn step_settled_is_unknown() -> TestResult {
    guard(passing()?, "step.settled")
}

fn close(w: &World, require: &str) -> TestResult<(String, u8)> {
    put(
        &w.kb.join(".writfold/runs.toml"),
        &format!("schema = \"writfold-run-policy/1\"\nclose_requires = [\"{require}\"]\n"),
    )?;
    let set = SetStatus {
        target: RUN.into(),
        state: "closed".into(),
        ..SetStatus::default()
    };
    call(w, Verb::Write(Write::SetStatus(set)))
}

fn close_requires(require: &str) -> TestResult {
    let control = complete()?;
    let run_dir = format!("runs/{RUN}");
    let (text, exit) = close(&control, require)?;
    assert_eq!(exit, 0, "{text}");
    assert!(!writfold_kb::runs::state::read_changes(&control.kb, &run_dir).is_empty());

    let w = complete()?;
    truncate_revision(&w)?;
    let (text, exit) = close(&w, require)?;
    assert_eq!(exit, 3, "{text}");
    assert!(text.contains(require), "{text}");
    assert!(writfold_kb::runs::state::read_changes(&w.kb, &run_dir).is_empty());
    Ok(())
}

#[test]
fn close_requires_named_gate_refuses_a_clean_close() -> TestResult {
    close_requires("gate:unit")
}

#[test]
fn close_requires_gates_met_refuses_a_clean_close() -> TestResult {
    close_requires("gates.met")
}

#[test]
fn close_requires_step_met_refuses_a_clean_close() -> TestResult {
    close_requires("step.met")
}

#[test]
fn close_requires_step_settled_refuses_a_clean_close() -> TestResult {
    close_requires("step.settled")
}
