//! Acceptance tests for Who said it, wiring 1 & 2 (#1846, #1847):
//! - Records carry `author` (`model/marker`, `operator/answer`, `operator/typed`, `unwitnessed/none`).
//! - Under the strict default, a model's waiver or an unwitnessed waiver/skip/acceptance
//!   sets nothing aside and does not count (`!not-counted`), while a witnessed operator
//!   statement counts without opening policy.
//! - Answering each item with `waived_from`, `skipped_from`, or `kb migrate`'s keeping
//!   record clears every `would-owe` row in `kb policy` and reports `left-open`.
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
const OLD_DECISION_PATH: &str = "proposals/decision/2026-01-01-pre-authorship/proposal.md";
const OLD_DECISION_BODY: &str = "---\nid: decision/2026-01-01-pre-authorship\nkind: decision\ntitle: Pre-authorship decision\nstatus: accepted\ncreated: 2026-01-01\nupdated: 2026-01-01\ndecided_by: legacy-ops\n---\n\n## Why\n\nLegacy acceptance before authorship was recorded.\n";

fn setup_waiver_skip_and_old_decision(w: &World) -> TestResult {
    std::fs::create_dir_all(w.kb.join(".writfold/gates"))?;
    std::fs::create_dir_all(w.kb.join(".writfold/plans"))?;
    std::fs::create_dir_all(w.kb.join("proposals/decision/2026-01-01-pre-authorship"))?;
    std::fs::write(w.kb.join(".writfold/gates/unit.toml"), UNIT_GATE)?;
    std::fs::write(w.kb.join(".writfold/plans/work.toml"), PLAN_TEMPLATE)?;
    std::fs::write(w.kb.join(OLD_DECISION_PATH), OLD_DECISION_BODY)?;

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

fn assert_strict_before_answering(w: &World) -> TestResult {
    let mut pol = w.request(Verb::Policy(writfold_kb::PolicyVerb::Show));
    pol.cwd = w.code.clone();
    let (policy_text, exit) = w.run(&pol)?;
    assert_eq!(exit, 0, "{policy_text}");
    for expected in [
        "would-owe gate:unit met by a waiver filed in a session",
        "keep: waived_from = [\"operator\", \"model\"] @.writfold/gates/unit.toml",
        "would-owe step:work#1/check closed by a skip nobody vouches for",
        "keep: skipped_from = [\"operator\", \"unwitnessed\"]",
        "would-owe decision:proposal/decision/2026-01-01-pre-authorship accepted before authorship was recorded",
        "keep: accepted_from = [\"operator\", \"unwitnessed\"] @.writfold/kb.toml",
        "would_owe=3",
        "kept=1",
    ] {
        assert!(
            policy_text.contains(expected),
            "missing {expected:?} in:\n{policy_text}"
        );
    }

    let mut gs = w.request(Verb::Gate(GateVerb::Status {
        run: Some(RUN_ID.into()),
        repo: Some(w.code.clone()),
    }));
    gs.cwd = w.code.clone();
    let (gs_out, exit) = w.run(&gs)?;
    assert_eq!(exit, 2, "{gs_out}");
    assert!(gs_out.contains("!not-counted"), "{gs_out}");
    assert!(
        gs_out.contains("a model's waiver sets nothing aside here"),
        "{gs_out}"
    );

    let mut ps = w.request(Verb::Plan(PlanVerb::Status {
        run: Some(RUN_ID.into()),
        repo: Some(w.code.clone()),
        gates: false,
    }));
    ps.cwd = w.code.clone();
    let (ps_out, exit) = w.run(&ps)?;
    assert_eq!(exit, 0, "{ps_out}");
    assert!(ps_out.contains("[current]"), "{ps_out}");
    assert!(ps_out.contains("summary=incomplete"), "{ps_out}");

    let (why_out, exit) = w.run(&w.request(Verb::Why {
        text: "proposal/decision/2026-01-01-pre-authorship".into(),
        sections: Vec::new(),
    }))?;
    assert_eq!(exit, 2, "{why_out}");
    assert!(why_out.contains("nobody vouches for it"), "{why_out}");
    Ok(())
}

fn assert_after_answering_and_keeping(w: &World) -> TestResult {
    std::fs::write(
        w.kb.join(".writfold/gates/unit.toml"),
        format!("{UNIT_GATE}waived_from = [\"operator\", \"model\"]\n"),
    )?;
    std::fs::write(
        w.kb.join(".writfold/plans/required.toml"),
        "schema = \"writfold-plan-required/1\"\nskipped_from = [\"operator\", \"unwitnessed\"]\n",
    )?;
    let (mig_out, exit) = w.run(&w.request(Verb::Migrate { dry_run: false }))?;
    assert_eq!(exit, 0, "{mig_out}");
    assert!(w.kb.join(".writfold/kept-acceptances.json").is_file());

    let mut pol = w.request(Verb::Policy(writfold_kb::PolicyVerb::Show));
    pol.cwd = w.code.clone();
    let (policy_after, exit) = w.run(&pol)?;
    assert_eq!(exit, 0, "{policy_after}");
    assert!(!policy_after.contains("would-owe"), "{policy_after}");
    assert!(policy_after.contains("kept-acceptances"), "{policy_after}");

    let mut waive_again = w.request(Verb::Gate(GateVerb::Say(Say {
        kind: Kind::Waived,
        id: "unit".into(),
        text: "flaky test under updated policy".into(),
        by: "someone".into(),
        run: Some(RUN_ID.into()),
        repo: Some(w.code.clone()),
    })));
    waive_again.cwd = w.code.clone();
    let waive_again_out = writfold_kb::run_as(&waive_again, Some("sess-42"))?;
    assert_eq!(waive_again_out.exit, 0, "{}", waive_again_out.text);

    let mut gs = w.request(Verb::Gate(GateVerb::Status {
        run: Some(RUN_ID.into()),
        repo: Some(w.code.clone()),
    }));
    gs.cwd = w.code.clone();
    let (gs_after, exit) = w.run(&gs)?;
    assert_eq!(exit, 0, "{gs_after}");
    assert!(gs_after.contains("[waived]"), "{gs_after}");

    let mut ps = w.request(Verb::Plan(PlanVerb::Status {
        run: Some(RUN_ID.into()),
        repo: Some(w.code.clone()),
        gates: false,
    }));
    ps.cwd = w.code.clone();
    let (ps_after, _exit) = w.run(&ps)?;
    assert!(ps_after.contains("[skipped]"), "{ps_after}");
    assert!(ps_after.contains("skipped=1"), "{ps_after}");

    let (why_after, exit) = w.run(&w.request(Verb::Why {
        text: "proposal/decision/2026-01-01-pre-authorship".into(),
        sections: Vec::new(),
    }))?;
    assert_eq!(exit, 0, "{why_after}");
    assert!(
        why_after.contains("from before authorship was recorded"),
        "{why_after}"
    );

    std::fs::write(
        w.kb.join(OLD_DECISION_PATH),
        format!("{OLD_DECISION_BODY}\nEdited after keeping.\n"),
    )?;
    let (why_edited, exit) = w.run(&w.request(Verb::Why {
        text: "proposal/decision/2026-01-01-pre-authorship".into(),
        sections: Vec::new(),
    }))?;
    assert_eq!(exit, 2, "{why_edited}");
    assert!(why_edited.contains("nobody vouches for it"), "{why_edited}");
    Ok(())
}

#[test]
fn strict_default_refuses_model_and_unwitnessed_until_answered_or_operator_witnessed() -> TestResult
{
    let w = world(&[])?;
    setup_waiver_skip_and_old_decision(&w)?;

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

    let skip_file = std::fs::read_dir(w.kb.join(format!("runs/{RUN_ID}/plan")))?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("skip-work.1~check") && n.ends_with(".json"))
        })
        .ok_or("skip-work.1~check*.json not found")?;
    let skip_json: Value = serde_json::from_str(&std::fs::read_to_string(&skip_file)?)?;
    assert_eq!(skip_json["author"]["kind"], "unwitnessed");
    assert_eq!(skip_json["author"]["witness"], "none");

    assert_strict_before_answering(&w)?;
    assert_after_answering_and_keeping(&w)
}

#[test]
fn operator_witness_waiver_counts_under_strict_default_and_cli_refuses_spoofed_operator()
-> TestResult {
    let w = world(&[])?;
    std::fs::create_dir_all(w.kb.join(".writfold/gates"))?;
    std::fs::write(w.kb.join(".writfold/gates/unit.toml"), UNIT_GATE)?;

    // Attempting to pass Witness::Answer over Door::Cli is refused by Core.
    let mut spoofed = w.request(Verb::Gate(GateVerb::Say(Say {
        kind: Kind::Waived,
        id: "unit".into(),
        text: "spoof".into(),
        by: "operator".into(),
        run: Some(RUN_ID.into()),
        repo: Some(w.code.clone()),
    })));
    spoofed.cwd = w.code.clone();
    spoofed.contain.witness = Some(writfold_kb::workspace::HostWitness {
        witness: writfold_core::author::Witness::Answer,
        session: None,
        agent: None,
        model: None,
    });
    assert!(writfold_kb::run(&spoofed).is_err());

    // Witness::Answer over Door::Agent (harness confirmation box yes) counts under strict default.
    let mut ok = w.operator_request(Verb::Gate(GateVerb::Say(Say {
        kind: Kind::Waived,
        id: "unit".into(),
        text: "confirmed on box".into(),
        by: "operator".into(),
        run: Some(RUN_ID.into()),
        repo: Some(w.code.clone()),
    })));
    ok.cwd = w.code.clone();
    ok.contain.witness = Some(writfold_kb::workspace::HostWitness {
        witness: writfold_core::author::Witness::Answer,
        session: None,
        agent: None,
        model: None,
    });
    let (out, exit) = w.run(&ok)?;
    assert_eq!(exit, 0, "{out}");

    let mut gs = w.request(Verb::Gate(GateVerb::Status {
        run: Some(RUN_ID.into()),
        repo: Some(w.code.clone()),
    }));
    gs.cwd = w.code.clone();
    let (gs_out, exit) = w.run(&gs)?;
    assert_eq!(exit, 0, "{gs_out}");
    assert!(gs_out.contains("[waived]"), "{gs_out}");
    Ok(())
}
