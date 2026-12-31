//! Integration tests for followed flows step 4 (#1886):
//! - `needs_flow` recursive unfolding and cycle refusal
//! - Host-loaded step skills and step-end / before-act gate timing (never after edit)
//! - `kb lint` deadlock (non-earlier owes) and subject-undo checks
//! - Acceptance (a): a deliver step writing code re-opens change flow's checks
//! - Acceptance (b): the next step named by a refusal is itself allowed
use super::helpers::{TestResult, make_fixture};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;
use writfold_core::followed::compose::GateTrigger;
use writfold_core::followed::{Actor, Entry, step_holds, step_stands};
use writfold_kb::guard::{flow_compose, flow_text, followed};
use writfold_kb::hook::{self, HookEnv};
use writfold_kb::lint::flow::deadlock_and_cycles;

fn write_nested_flows(root: &Path) -> TestResult {
    std::fs::write(
        root.join(".writfold/flows/research.toml"),
        "schema = \"writfold-flow/1\"\n\
         id = \"research\"\n\
         [[step]]\n\
         id = \"framed\"\n\
         skill = \"api-style\"\n\
         [[step]]\n\
         id = \"studied\"\n\
         owes = [\"framed\"]\n",
    )?;
    std::fs::write(
        root.join(".writfold/flows/change.toml"),
        "schema = \"writfold-flow/1\"\n\
         id = \"change\"\n\
         [[step]]\n\
         id = \"framed\"\n\
         skill = \"api-style\"\n\
         [[step]]\n\
         id = \"edited\"\n\
         owes = [\"framed\"]\n\
         writes = [\"services/**\"]\n\
         [[step]]\n\
         id = \"verified\"\n\
         owes = [\"edited\"]\n\
         gates = [\"unit\"]\n",
    )?;
    std::fs::write(
        root.join(".writfold/flows/deliver.toml"),
        "schema = \"writfold-flow/1\"\n\
         id = \"deliver\"\n\
         [[step]]\n\
         id = \"opened\"\n\
         writes = [\"deliveries/**\"]\n",
    )?;
    std::fs::write(
        root.join(".writfold/flows/task.toml"),
        "schema = \"writfold-flow/1\"\n\
         id = \"task\"\n\
         [[step]]\n\
         id = \"research\"\n\
         needs_flow = \"research\"\n\
         [[step]]\n\
         id = \"change\"\n\
         needs_flow = \"change\"\n\
         owes = [\"research\"]\n\
         [[step]]\n\
         id = \"deliver\"\n\
         needs_flow = \"deliver\"\n\
         owes = [\"change\"]\n",
    )?;
    Ok(())
}

pub fn test_flows_in_flows_and_host_steps() -> TestResult {
    let (dir, ws) = make_fixture("flow-step4-compose")?;
    let root = dir.path();
    write_nested_flows(root)?;

    let flows = flow_text::flows(&ws, root);
    let unfolded = flow_compose::unfold("task", &flows)
        .map_err(|e| format!("unexpected unfold error: {e:?}"))?;
    let ids: Vec<&str> = unfolded.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "research/framed",
            "research/studied",
            "change/framed",
            "change/edited",
            "change/verified",
            "deliver/opened",
        ]
    );
    // Cross-flow owes were wired to the terminal step of the preceding sub-flow.
    assert_eq!(unfolded[2].owes, vec!["research/studied".to_owned()]);
    assert_eq!(unfolded[5].owes, vec!["change/verified".to_owned()]);

    // Stratified task flow passes deadlock lint cleanly.
    let clean = deadlock_and_cycles(root, Some(root));
    assert!(
        clean.diagnostics.is_empty(),
        "unexpected lint findings: {:?}",
        clean.diagnostics
    );

    // Host step skill loading and gate timing (never after each edit).
    let sid = "s-host";
    followed::transition(&ws, sid, Some("task"), Entry::Named, Actor::Operator)?;
    let state0 = followed::load(&ws, sid);
    let plan0 = flow_compose::host_plan(&unfolded, &state0, &[], GateTrigger::AfterEdit);
    assert_eq!(plan0.step_id.as_deref(), Some("research/framed"));
    assert_eq!(plan0.load_skill.as_deref(), Some("api-style"));
    assert!(plan0.run_gates.is_empty());

    // Once skill is loaded, host does not reload it.
    let plan0_loaded = flow_compose::host_plan(
        &unfolded,
        &state0,
        &["api-style".into()],
        GateTrigger::AfterEdit,
    );
    assert_eq!(plan0_loaded.load_skill, None);

    // Advance through research/framed..change/edited so change/verified is current.
    for step in [
        "research/framed",
        "research/studied",
        "change/framed",
        "change/edited",
    ] {
        followed::record_step(&ws, sid, step, "did")?;
    }
    let state_verify = followed::load(&ws, sid);
    // After an ordinary edit: gates MUST NOT run.
    let on_edit = flow_compose::host_plan(&unfolded, &state_verify, &[], GateTrigger::AfterEdit);
    assert_eq!(on_edit.step_id.as_deref(), Some("change/verified"));
    assert!(on_edit.run_gates.is_empty());
    // At step end and before a guarded act: gates DO run.
    let on_end = flow_compose::host_plan(&unfolded, &state_verify, &[], GateTrigger::StepEnd);
    assert_eq!(on_end.run_gates, vec!["unit".to_owned()]);
    let on_act = flow_compose::host_plan(&unfolded, &state_verify, &[], GateTrigger::BeforeAct);
    assert_eq!(on_act.run_gates, vec!["unit".to_owned()]);
    Ok(())
}

pub fn test_cycle_deadlock_and_subject_undo_lint() -> TestResult {
    let (dir, ws) = make_fixture("flow-step4-lint")?;
    let root = dir.path();

    // 1. Cycle via needs_flow: a -> b -> a is refused cleanly.
    std::fs::write(
        root.join(".writfold/flows/alpha.toml"),
        "schema = \"writfold-flow/1\"\nid = \"alpha\"\n[[step]]\nid = \"go\"\nneeds_flow = \"beta\"\n",
    )?;
    std::fs::write(
        root.join(".writfold/flows/beta.toml"),
        "schema = \"writfold-flow/1\"\nid = \"beta\"\n[[step]]\nid = \"back\"\nneeds_flow = \"alpha\"\n",
    )?;
    let flows = flow_text::flows(&ws, root);
    let cyc_err = flow_compose::unfold("alpha", &flows).err();
    assert_eq!(
        cyc_err,
        Some(flow_compose::UnfoldError::Cycle {
            flow: "alpha".into(),
            chain: vec!["alpha".into(), "beta".into(), "alpha".into()],
        }),
        "expected exact cycle refusal chain"
    );
    let cyc_lint = deadlock_and_cycles(root, Some(root));
    assert!(
        cyc_lint.diagnostics.iter().any(|d| d.code == "flow.cycle"),
        "expected flow.cycle diagnostic: {:?}",
        cyc_lint.diagnostics
    );

    // 2. Non-earlier owes (deadlock) and later step undoing earlier step's subject.
    std::fs::remove_file(root.join(".writfold/flows/alpha.toml"))?;
    std::fs::remove_file(root.join(".writfold/flows/beta.toml"))?;
    std::fs::write(
        root.join(".writfold/flows/deadlock.toml"),
        "schema = \"writfold-flow/1\"\n\
         id = \"deadlock\"\n\
         [[step]]\n\
         id = \"first\"\n\
         owes = [\"second\"]\n\
         [[step]]\n\
         id = \"second\"\n\
         owes = [\"first\"]\n",
    )?;
    std::fs::write(
        root.join(".writfold/flows/undo.toml"),
        "schema = \"writfold-flow/1\"\n\
         id = \"undo\"\n\
         [[step]]\n\
         id = \"verified\"\n\
         gates = [\"unit\"]\n\
         [[step]]\n\
         id = \"deliver\"\n\
         owes = [\"verified\"]\n\
         writes = [\"services/**\"]\n",
    )?;
    let report = deadlock_and_cycles(root, Some(root));
    assert!(
        report.diagnostics.iter().any(|d| d.code == "flow.deadlock"),
        "expected flow.deadlock diagnostic: {:?}",
        report.diagnostics
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "flow.subject-undo"),
        "expected flow.subject-undo diagnostic: {:?}",
        report.diagnostics
    );
    Ok(())
}

pub fn test_deliver_write_reopens_checks_and_next_step_is_allowed() -> TestResult {
    let (dir, ws) = make_fixture("flow-step4-accept")?;
    let root = dir.path();
    write_nested_flows(root)?;

    let flows = flow_text::flows(&ws, root);
    let unfolded = flow_compose::unfold("task", &flows)
        .map_err(|e| format!("unexpected unfold error: {e:?}"))?;
    let step_ids: Vec<String> = unfolded.iter().map(|s| s.id.clone()).collect();
    let sid = "s-accept";
    followed::transition(&ws, sid, Some("task"), Entry::Named, Actor::Operator)?;

    // Acceptance (b) from empty trace: deliver/opened is directly blocked by
    // change/verified, while refusing deliver/opened walks down to research/framed,
    // which has no unmet dependencies of its own (so it is itself allowed!).
    let state0 = followed::load(&ws, sid);
    assert_eq!(
        flow_compose::direct_blocker(&unfolded, "deliver/opened", &state0).as_deref(),
        Some("change/verified")
    );
    let next0 = flow_compose::refusal_next_step(&unfolded, "deliver/opened", &state0);
    assert_eq!(next0.as_deref(), Some("research/framed"));
    assert_eq!(
        flow_compose::refusal_next_step(&unfolded, "research/framed", &state0),
        None,
        "named next step must itself be allowed"
    );

    // Complete research and change (including change/verified).
    for step in [
        "research/framed",
        "research/studied",
        "change/framed",
        "change/edited",
        "change/verified",
    ] {
        followed::record_step(&ws, sid, step, "did")?;
    }
    let state_ready = followed::load(&ws, sid);
    let trace_ready = followed::trace_events(&step_ids, &state_ready);
    assert!(step_stands(4, &trace_ready) && step_holds(4, &trace_ready));
    assert_eq!(
        flow_compose::refusal_next_step(&unfolded, "deliver/opened", &state_ready),
        None
    );

    // Acceptance (a): during deliver, a code write touches services/api/handler.rs
    // via post-tool-use hook -> change/verified is immediately re-opened!
    let post = json!({
        "hook_event_name": "PostToolUse",
        "session_id": sid,
        "cwd": root.display().to_string(),
        "tool_name": "Edit",
        "tool_input": {"file_path": root.join("services/api/handler.rs").display().to_string()},
    });
    let env = HookEnv {
        kb: Some(root.to_path_buf()),
        cwd: root.to_path_buf(),
        now: Some(250),
        home: None,
    };
    let _ = hook::run("post-tool-use", &post.to_string(), &env);

    let state_after = followed::load(&ws, sid);
    let trace_after = followed::trace_events(&step_ids, &state_after);
    assert!(
        !step_stands(4, &trace_after) && !step_holds(4, &trace_after),
        "deliver step writing code must re-open change/verified"
    );
    // And refusing deliver/opened now names change/verified, which IS itself allowed!
    let next_after = flow_compose::refusal_next_step(&unfolded, "deliver/opened", &state_after);
    assert_eq!(next_after.as_deref(), Some("change/verified"));
    assert_eq!(
        flow_compose::refusal_next_step(&unfolded, "change/verified", &state_after),
        None,
        "re-opened change/verified must itself be allowed to run"
    );

    // Also verify record_write_moves leaves unrelated writes alone.
    let mut scopes = BTreeMap::new();
    scopes.insert("unit".to_owned(), vec!["services/**".to_owned()]);
    let untouched =
        flow_compose::record_write_moves(&ws, sid, &unfolded, &scopes, "deliveries/pr-notes.md")?;
    assert!(untouched.is_empty());
    Ok(())
}
