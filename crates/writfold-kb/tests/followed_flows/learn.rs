//! Integration tests for followed flows step 6 (#1888):
//! - Retired built-in `run.reflected` / `research.backfilled` requirements
//! - Starter `flow learn` (`kb init --example learn`) with editable skills & gates
//! - `proposal_changes_no_flow` via `propose flow` and operator-only `proposals accept`
use super::helpers::{TestResult, make_fixture};
use std::path::Path;
use writfold_core::author::Witness;
use writfold_kb::gate::GateVerb;
use writfold_kb::guard::{flow_compose, flow_text};
use writfold_kb::init::Init;
use writfold_kb::lint::flow::deadlock_and_cycles;
use writfold_kb::proposal::{ProposalVerb, ProposeFlow, Store};
use writfold_kb::workspace::HostWitness;
use writfold_kb::write::Write;
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_kb::{Request, Verb};

pub const NOW: i64 = 1_794_355_200; // 2026-11-11T00:00:00Z

pub fn req(kb: &Path, cwd: &Path, verb: Verb) -> Request {
    Request {
        verb,
        kb: Some(kb.to_path_buf()),
        cwd: cwd.to_path_buf(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    }
}

pub fn run_model(kb: &Path, cwd: &Path, session: &str, verb: Verb) -> TestResult<(String, u8)> {
    let out = writfold_kb::run_as(&req(kb, cwd, verb), Some(session))?;
    Ok((out.text, out.exit))
}

pub fn run_operator(kb: &Path, cwd: &Path, verb: Verb) -> TestResult<(String, u8)> {
    let mut r = req(kb, cwd, verb);
    r.contain.door = writfold_kb::gate::contain::Door::Agent;
    r.contain.witness = Some(HostWitness {
        witness: Witness::Typed,
        session: None,
        agent: None,
        model: None,
    });
    let out = writfold_kb::run(&r)?;
    Ok((out.text, out.exit))
}

pub fn run_unwitnessed(kb: &Path, cwd: &Path, verb: Verb) -> TestResult<(String, u8)> {
    let out = writfold_kb::run(&req(kb, cwd, verb))?;
    Ok((out.text, out.exit))
}

pub fn start_run(kb: &Path, cwd: &Path, task: &str) -> TestResult<String> {
    let cp = Write::Checkpoint(Checkpoint {
        run: None,
        new_run: Some(NewRun {
            project: "svc".into(),
            task: task.into(),
            mode: Some("authoring".into()),
            key: None,
        }),
        note: "started".into(),
        artifacts: Vec::new(),
    });
    let (out, exit) = run_unwitnessed(kb, cwd, Verb::Write(cp))?;
    assert_eq!(exit, 0, "{out}");
    out.lines()
        .find_map(|l| l.split_whitespace().find(|t| t.starts_with("run-")))
        .map(str::to_owned)
        .ok_or_else(|| format!("no run id in: {out}").into())
}

pub fn add_cp(kb: &Path, cwd: &Path, run: &str, note: &str) -> TestResult {
    let cp = Write::Checkpoint(Checkpoint {
        run: Some(run.into()),
        new_run: None,
        note: note.into(),
        artifacts: Vec::new(),
    });
    let (out, exit) = run_unwitnessed(kb, cwd, Verb::Write(cp))?;
    assert_eq!(exit, 0, "{out}");
    Ok(())
}

pub fn run_gate(
    kb: &Path,
    cwd: &Path,
    run: &str,
    id: &str,
    record: Option<&str>,
) -> TestResult<(String, u8)> {
    let verb = Verb::Gate(GateVerb::Run {
        id: id.into(),
        run: Some(run.into()),
        repo: Some(cwd.to_path_buf()),
        record: record.map(str::to_owned),
        base: None,
    });
    run_unwitnessed(kb, cwd, verb)
}

pub fn init_learn(root: &Path) -> TestResult {
    let init = Verb::Init(Init {
        dir: None,
        example: Some("learn".into()),
        dry_run: false,
    });
    let (out, exit) = run_unwitnessed(root, root, init)?;
    assert_eq!(exit, 0, "{out}");
    for rel in [
        ".writfold/flows/learn.toml",
        ".writfold/skills/grow-kb.toml",
        ".writfold/skills/reflect.toml",
        ".writfold/gates/findings-have-sources.toml",
        ".writfold/gates/reflection-written.toml",
    ] {
        assert!(out.contains(&format!("wrote {rel}")), "{out}");
    }
    Ok(())
}

pub fn proposal_id_from(text: &str) -> TestResult<String> {
    text.lines()
        .find_map(|l| {
            l.strip_prefix("proposal ")
                .and_then(|r| r.split_whitespace().next())
        })
        .map(str::to_owned)
        .ok_or_else(|| format!("no proposal id in:\n{text}").into())
}

fn check_retired_builtins_refused() -> TestResult {
    let nowhere = Path::new("/nonexistent/.writfold/gates");
    for retired in ["research.backfilled", "run.reflected"] {
        let text = format!(
            "schema = \"writfold-gate/1\"\nid = \"legacy\"\nversion = 1\nclass = \"run-record\"\nrequire = [\"{retired}\"]\n"
        );
        let err = writfold_kb::gate::def::parse(
            &text,
            "legacy",
            writfold_kb::gate::def::Origin::Kb,
            nowhere,
        )
        .err()
        .ok_or("expected retired requirement refusal")?
        .to_string();
        assert!(
            err.contains("retired") && err.contains("--example learn"),
            "{retired}: {err}"
        );
    }
    Ok(())
}

fn check_learn_gates_end_to_end(root: &Path) -> TestResult {
    let run1 = start_run(root, root, "learn gate check")?;
    assert_eq!(
        run_gate(root, root, &run1, "findings-have-sources", None)?.1,
        2
    );
    assert_eq!(
        run_gate(root, root, &run1, "reflection-written", None)?.1,
        2
    );

    add_cp(root, root, &run1, "no findings: already documented")?;
    assert_eq!(
        run_gate(root, root, &run1, "findings-have-sources", None)?.1,
        0
    );

    add_cp(root, root, &run1, "reflection: flow worked cleanly")?;
    assert_eq!(
        run_gate(root, root, &run1, "reflection-written", None)?.1,
        2
    );
    add_cp(root, root, &run1, "no proposal: nothing to change")?;
    assert_eq!(
        run_gate(root, root, &run1, "reflection-written", None)?.1,
        0
    );

    let run2 = start_run(root, root, "missing cite check")?;
    add_cp(
        root,
        root,
        &run2,
        "Found bug ⟦cite kind=src repo=svc path=services/api/missing.rs⟧",
    )?;
    assert_eq!(
        run_gate(root, root, &run2, "findings-have-sources", None)?.1,
        2
    );
    let run3 = start_run(root, root, "valid cite check")?;
    add_cp(
        root,
        root,
        &run3,
        "Found bug ⟦cite kind=src repo=svc path=services/api/handler.rs⟧",
    )?;
    assert_eq!(
        run_gate(root, root, &run3, "findings-have-sources", None)?.1,
        0
    );
    Ok(())
}

pub fn test_starter_learn_flow_and_retired_builtins() -> TestResult {
    check_retired_builtins_refused()?;
    let (dir, ws) = make_fixture("flow-step6-learn")?;
    let root = dir.path();
    init_learn(root)?;
    std::fs::write(
        root.join(".writfold/flows/task.toml"),
        "schema = \"writfold-flow/1\"\nid = \"task\"\n\
         [[step]]\nid = \"work\"\nwrites = [\"services/**\"]\n\
         [[step]]\nid = \"verify\"\nowes = [\"work\"]\ngates = [\"unit\"]\n\
         [[step]]\nid = \"learn\"\nneeds_flow = \"learn\"\nowes = [\"verify\"]\n",
    )?;
    let flows = flow_text::flows(&ws, root);
    let unfolded =
        flow_compose::unfold("task", &flows).map_err(|e| format!("unfold task failed: {e:?}"))?;
    let ids: Vec<&str> = unfolded.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["work", "verify", "learn/grown", "learn/reflected"]
    );
    let lint = deadlock_and_cycles(root, Some(root));
    assert!(lint.diagnostics.is_empty(), "{:?}", lint.diagnostics);
    check_learn_gates_end_to_end(root)?;
    std::fs::remove_file(root.join(".writfold/flows/learn.toml"))?;
    assert!(!flow_text::flows(&ws, root).iter().any(|f| f.id == "learn"));
    Ok(())
}

fn check_non_operator_cannot_accept_flow(
    root: &Path,
    active_path: &Path,
    original: &str,
    pid: &str,
) -> TestResult {
    let model_accept = run_model(
        root,
        root,
        "s-other-model",
        Verb::Proposal(ProposalVerb::Accept { id: pid.into() }),
    );
    assert!(model_accept.is_err_and(|e| {
        e.to_string()
            .contains("only an operator may accept a flow proposal")
    }));
    assert_eq!(std::fs::read_to_string(active_path)?, original);
    let unwitnessed = run_unwitnessed(
        root,
        root,
        Verb::Proposal(ProposalVerb::Accept { id: pid.into() }),
    );
    assert!(unwitnessed.is_err_and(|e| {
        e.to_string()
            .contains("only an operator may accept a flow proposal")
    }));
    assert_eq!(std::fs::read_to_string(active_path)?, original);
    Ok(())
}

fn check_stale_base_flow_proposal_refused(
    root: &Path,
    active_path: &Path,
    updated: &str,
    run_id: &str,
) -> TestResult {
    let draft2 = root.join("draft-learn-2.toml");
    std::fs::write(&draft2, format!("{updated}# v2\n"))?;
    let propose2 = Verb::Proposal(ProposalVerb::Flow(Box::new(ProposeFlow {
        flow: "learn".into(),
        from: draft2,
        reason: Some("comment".into()),
        session: Some("s-reflect".into()),
        run: Some(run_id.into()),
        store: Some(Store::Local),
    })));
    let (p2_out, p2_code) = run_model(root, root, "s-reflect", propose2)?;
    assert_eq!(p2_code, 0, "{p2_out}");
    let pid2 = proposal_id_from(&p2_out)?;
    let hand_edited = format!("{updated}# hand edit\n");
    std::fs::write(active_path, &hand_edited)?;
    let stale_acc = run_operator(
        root,
        root,
        Verb::Proposal(ProposalVerb::Accept { id: pid2 }),
    );
    assert!(stale_acc.is_err_and(|e| {
        e.to_string()
            .contains("changed since this proposal was filed")
    }));
    assert_eq!(std::fs::read_to_string(active_path)?, hand_edited);
    Ok(())
}

pub fn test_reflection_proposes_flow_change_until_operator_accepts() -> TestResult {
    let (dir, ws) = make_fixture("flow-step6-flow-proposal")?;
    let root = dir.path();
    init_learn(root)?;
    let active_path = root.join(".writfold/flows/learn.toml");
    let original = std::fs::read_to_string(&active_path)?;
    let run_id = start_run(root, root, "propose flow edit")?;
    add_cp(root, root, &run_id, "reflection: add run.current guard")?;
    let draft_path = root.join("draft-learn.toml");
    let updated = format!(
        "{original}\n[[before]]\nid = \"cite-first\"\nkinds = [\"write\"]\npaths = [\"services/**\"]\nrequire = [\"run.current\"]\n"
    );
    std::fs::write(&draft_path, &updated)?;
    let propose = Verb::Proposal(ProposalVerb::Flow(Box::new(ProposeFlow {
        flow: "learn".into(),
        from: draft_path,
        reason: Some("require an open run before edits".into()),
        session: Some("s-reflect".into()),
        run: Some(run_id.clone()),
        store: Some(Store::Tracked),
    })));
    let (prop_out, prop_code) = run_model(root, root, "s-reflect", propose)?;
    assert_eq!(prop_code, 0, "{prop_out}");
    let pid = proposal_id_from(&prop_out)?;
    assert_eq!(std::fs::read_to_string(&active_path)?, original);
    assert!(!flow_text::show(&ws, root, Some("learn")).contains("cite-first"));
    let lint_report = writfold_kb::proposal::lint::check(root);
    assert!(lint_report.diagnostics.is_empty(), "{:?}", lint_report);
    assert_eq!(
        run_gate(root, root, &run_id, "reflection-written", None)?.1,
        0
    );
    check_non_operator_cannot_accept_flow(root, &active_path, &original, &pid)?;
    let (acc_out, acc_code) =
        run_operator(root, root, Verb::Proposal(ProposalVerb::Accept { id: pid }))?;
    assert_eq!(acc_code, 0, "{acc_out}");
    assert_eq!(std::fs::read_to_string(&active_path)?, updated);
    assert!(flow_text::show(&ws, root, Some("learn")).contains("before a write to services/**"));
    check_stale_base_flow_proposal_refused(root, &active_path, &updated, &run_id)
}
