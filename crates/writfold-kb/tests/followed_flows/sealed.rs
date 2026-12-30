//! Test body for sealed gates, local caught-share floor, and retry disclosure (#1889).
use super::helpers::{TestResult, make_fixture, make_receipt};
use serde_json::json;
use writfold_core::gate::Outcome;
use writfold_core::gate::sealed::SealVerdict;
use writfold_kb::gate::seal::{self, SealSpec};
use writfold_kb::guard::site;

pub fn test_sealed_gates() -> TestResult {
    let (dir, ws) = make_fixture("flow-sealed")?;
    let root = dir.path();

    let manifest = seal::seal_run(
        &ws,
        "run-1",
        root,
        &[SealSpec {
            gate: "unit".into(),
            held_out: true,
            extra_paths: vec!["checks/unit.sh".into()],
            caught: 2,
            planted: 12,
        }],
    )?;
    assert_eq!(manifest.gates.len(), 1);
    assert_eq!(seal::verify(&ws, "run-1", "unit").0, SealVerdict::Intact);
    assert_eq!(
        seal::judge_outcome(Outcome::Pass, SealVerdict::Intact),
        Outcome::Pass
    );

    let write_ev = json!({
        "hook_event_name": "PreToolUse", "session_id": "s-seal",
        "cwd": root.display().to_string(), "tool_name": "Write",
        "tool_input": {"file_path": "checks/unit.sh"},
    });
    let sited = site::decide(
        &ws,
        write_ev.as_object().ok_or("obj")?,
        (root, None),
        300,
        writfold_core::site::Posture::Deny,
    );
    assert_eq!(sited.decision, writfold_core::guard::Decision::Deny);
    assert!(sited.reasons.iter().any(|r| r.contains("sealed check")));

    let notes = seal::status_notes(&ws, "run-1", "unit");
    assert!(
        notes
            .iter()
            .any(|n| n.contains("weak-gate floor warning (<25%)"))
    );
    let agent_view = seal::render_verdict("unit", Outcome::Fail, true, false, "secret assertion");
    assert_eq!(agent_view, "held-out gate unit: fail");
    assert!(
        seal::render_verdict("unit", Outcome::Fail, true, true, "secret assertion")
            .contains("secret assertion")
    );

    std::fs::write(
        root.join("checks/unit.sh"),
        "#!/bin/sh\n# tampered\nexit 0\n",
    )?;
    let (verdict, changed) = seal::verify(&ws, "run-1", "unit");
    assert_eq!(verdict, SealVerdict::Voided);
    assert!(changed.iter().any(|p| p == "checks/unit.sh"));
    assert_eq!(
        seal::judge_outcome(Outcome::Pass, verdict),
        Outcome::Unknown
    );
    assert!(
        seal::status_notes(&ws, "run-1", "unit")
            .iter()
            .any(|n| n.contains("seal voided"))
    );

    let (r1, r2, r3) = (
        make_receipt(root, 1, 1)?,
        make_receipt(root, 2, 1)?,
        make_receipt(root, 3, 0)?,
    );
    assert_eq!(
        seal::format_retry(&[&r1, &r2, &r3], true),
        Some("passed after 2 failed attempts".to_owned())
    );
    assert_eq!(seal::format_retry(&[&r3], true), None);
    assert_eq!(seal::format_retry(&[&r1, &r2], false), None);
    Ok(())
}
