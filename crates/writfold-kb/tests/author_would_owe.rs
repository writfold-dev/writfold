//! Acceptance tests for Who said it, wiring 1 (#1846):
//! - Records carry `author` (`model/marker` in a session, `unwitnessed/none` outside).
//! - `kb policy` prints `would-owe` rows for a model's waiver, an unwitnessed skip,
//!   and an old acceptance, with the config line that keeps each as-is.
//! - Nothing counts differently yet (`gate status` and `plan status` unchanged).
mod support;

use serde_json::Value;
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::statement::Kind;
use writfold_kb::gate::{GateVerb, Say};
use writfold_kb::plan::PlanVerb;

const UNIT_GATE: &str = "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 60\nscope = [\"**\"]\n";
const PLAN_TEMPLATE: &str =
    "schema = \"writfold-plan/1\"\nname = \"work\"\nsteps = [\"check: unit\"]\n";
const RUN_ID: &str = "run-20261101T090000Z-a1b2c3";

fn setup_waiver_and_skip(w: &World) -> TestResult {
    std::fs::create_dir_all(w.kb.join(".writfold/gates"))?;
    std::fs::create_dir_all(w.kb.join(".writfold/plans"))?;
    std::fs::write(w.kb.join(".writfold/gates/unit.toml"), UNIT_GATE)?;
    std::fs::write(w.kb.join(".writfold/plans/work.toml"), PLAN_TEMPLATE)?;

    let mut set = w.request(Verb::Plan(PlanVerb::Set {
        template: Some("work".into()),
        from: None,
        run: Some(RUN_ID.into()),
        repo: Some(w.code.clone()),
    }));
    set.cwd = w.code.clone();
    let (out, exit) = w.run(&set)?;
    assert_eq!(exit, 0, "{out}");

    // 1. Model files a waiver inside a session ($WRITFOLD_SESSION marker -> model/marker).
    let mut waive = w.request(Verb::Gate(GateVerb::Say(Say {
        kind: Kind::Waived,
        id: "unit".into(),
        text: "flaky test".into(),
        by: "someone".into(),
        run: Some(RUN_ID.into()),
        repo: Some(w.code.clone()),
    })));
    waive.cwd = w.code.clone();
    let waive_out = writfold_kb::run_as(&waive, Some("sess-42"))?;
    assert_eq!(waive_out.exit, 0, "{}", waive_out.text);

    // 2. Unwitnessed skip outside any session (`unwitnessed/none`).
    let mut skip = w.request(Verb::Plan(PlanVerb::Skip {
        reason: "skipping without witness".into(),
        by: "operator".into(),
        run: Some(RUN_ID.into()),
        repo: Some(w.code.clone()),
    }));
    skip.cwd = w.code.clone();
    let (skip_out, exit) = w.run(&skip)?;
    assert_eq!(exit, 0, "{skip_out}");
    Ok(())
}

#[test]
fn waivers_and_skips_write_author_stamp_and_policy_lists_would_owe_rows() -> TestResult {
    let w = world(&[])?;
    setup_waiver_and_skip(&w)?;

    let stmt_dir = w.kb.join(format!("runs/{RUN_ID}/statements"));
    let stmt_file = std::fs::read_dir(&stmt_dir)?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("unit-"))
        .ok_or("missing unit waiver file")?
        .path();
    let stmt_json: Value = serde_json::from_str(&std::fs::read_to_string(&stmt_file)?)?;
    assert_eq!(stmt_json["author"]["kind"], "model");
    assert_eq!(stmt_json["author"]["witness"], "marker");
    assert_eq!(stmt_json["author"]["session"], "sess-42");

    let skip_file =
        w.kb.join(format!("runs/{RUN_ID}/plan/skip-work.1~check.json"));
    let skip_json: Value = serde_json::from_str(&std::fs::read_to_string(&skip_file)?)?;
    assert_eq!(skip_json["author"]["kind"], "unwitnessed");
    assert_eq!(skip_json["author"]["witness"], "none");

    let mut pol = w.request(Verb::Policy);
    pol.cwd = w.code.clone();
    let (policy_text, exit) = w.run(&pol)?;
    assert_eq!(exit, 0, "{policy_text}");
    for expected in [
        "would-owe gate:unit met by a waiver filed in a session",
        "keep: waived_from = [\"operator\", \"model\"] @.writfold/gates/unit.toml",
        "would-owe step:work#1/check closed by a skip nobody vouches for",
        "keep: skipped_from = [\"operator\", \"unwitnessed\"]",
        "would-owe decision:proposal/decision/2026-03-02-batch-ledger-writes accepted before authorship was recorded",
        "keep: accepted_from = [\"operator\", \"unwitnessed\"]",
        "would_owe=3",
        "kept=1",
    ] {
        assert!(
            policy_text.contains(expected),
            "missing {expected:?} in:\n{policy_text}"
        );
    }

    // Nothing counts differently yet: gate status still reads `waived`, plan status still reads `skipped`.
    let mut gs = w.request(Verb::Gate(GateVerb::Status {
        run: Some(RUN_ID.into()),
        repo: Some(w.code.clone()),
    }));
    gs.cwd = w.code.clone();
    let (gs_out, exit) = w.run(&gs)?;
    assert_eq!(exit, 0, "{gs_out}");
    assert!(gs_out.contains("[waived]"), "{gs_out}");

    let mut ps = w.request(Verb::Plan(PlanVerb::Status {
        run: Some(RUN_ID.into()),
        repo: Some(w.code.clone()),
        gates: false,
    }));
    ps.cwd = w.code.clone();
    let (ps_out, exit) = w.run(&ps)?;
    assert_eq!(exit, 0, "{ps_out}");
    assert!(ps_out.contains("[skipped]"), "{ps_out}");
    Ok(())
}
