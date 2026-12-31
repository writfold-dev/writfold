//! Integration tests for `record.settled:<id>` (#1888, `loop_proves_no_claim`
//! and `moved_subject_stales_settled`).
use super::helpers::{TestResult, git, make_fixture, write_hook};
use super::learn::{
    proposal_id_from, run_gate, run_model, run_operator, run_unwitnessed, start_run,
};
use std::path::Path;
use writfold_kb::Verb;
use writfold_kb::proposal::{ProposalVerb, Propose, Store};
use writfold_kb::write::Write;
use writfold_kb::write::cite::CiteMake;
use writfold_kb::write::record::Ticket;

fn write_settled_flow(root: &Path, id: &str, record_id: &str) -> TestResult {
    std::fs::write(
        root.join(".writfold/flows/change.toml"),
        format!(
            "schema = \"writfold-flow/1\"\n\
             id = \"change\"\n\
             [[before]]\n\
             id = \"{id}\"\n\
             kinds = [\"write\"]\n\
             paths = [\"services/api/**\"]\n\
             require = [\"record.settled:{record_id}\"]\n"
        ),
    )?;
    Ok(())
}

fn check_direct_model_and_gate_receipt(root: &Path, run_id: &str) -> TestResult {
    let deny0 = write_hook(root, "s-run1", "services/api/handler.rs");
    assert!(deny0.stdout.contains("\"deny\"") && deny0.stdout.contains("not in the KB"));

    let model_ticket = Verb::Write(Write::Ticket(Ticket {
        ticket: "SVC-1".into(),
        title: "Model direct claim".into(),
        ..Ticket::default()
    }));
    assert_eq!(run_model(root, root, "s-run1", model_ticket)?.1, 0);
    for sid in ["s-run1", "s-run2"] {
        let d = write_hook(root, sid, "services/api/handler.rs");
        assert!(
            d.stdout.contains("\"deny\"") && d.stdout.contains("author: model"),
            "{sid}: {}",
            d.stdout
        );
    }

    assert_eq!(run_gate(root, root, run_id, "unit", Some("SVC-1"))?.1, 0);
    assert!(
        write_hook(root, "s-run2", "services/api/handler.rs")
            .stdout
            .is_empty()
    );

    std::fs::write(
        root.join("services/api/handler.rs"),
        "pub fn handle() -> i32 {\n    2\n}\n",
    )?;
    assert!(
        write_hook(root, "s-run2", "services/api/handler.rs")
            .stdout
            .contains("\"deny\"")
    );
    git(root, &["checkout", "--", "services/api/handler.rs"])?;
    Ok(())
}

fn check_cross_run_model_curation_never_settles(root: &Path, run_id: &str) -> TestResult {
    write_settled_flow(root, "needs-settled-2", "SVC-2")?;
    let propose_t2 = Verb::Proposal(ProposalVerb::Propose(Box::new(Propose {
        write: Write::Ticket(Ticket {
            ticket: "SVC-2".into(),
            title: "Proposed by model 1".into(),
            ..Ticket::default()
        }),
        session: Some("s-run1".into()),
        run: Some(run_id.into()),
        store: Some(Store::Tracked),
    })));
    let (prop_out, code) = run_model(root, root, "s-run1", propose_t2)?;
    assert_eq!(code, 0, "{prop_out}");
    let pid2 = proposal_id_from(&prop_out)?;
    assert!(
        write_hook(root, "s-run2", "services/api/handler.rs")
            .stdout
            .contains("\"deny\"")
    );

    let (acc_out, acc_code) = run_model(
        root,
        root,
        "s-run2",
        Verb::Proposal(ProposalVerb::Accept { id: pid2 }),
    )?;
    assert_eq!(acc_code, 0, "{acc_out}");
    for sid in ["s-run2", "s-run3"] {
        let d = write_hook(root, sid, "services/api/handler.rs");
        assert!(
            d.stdout.contains("\"deny\"") && d.stdout.contains("author: model"),
            "{sid}: {}",
            d.stdout
        );
    }
    Ok(())
}

fn check_operator_settled_and_moved_subject_stales(root: &Path, run_id: &str) -> TestResult {
    let (cite_out, cite_code) = run_unwitnessed(
        root,
        root,
        Verb::Write(Write::CiteMake(CiteMake {
            repo: "svc".into(),
            path: "services/api/handler.rs".into(),
            first: 1,
            last: 3,
            sym: None,
            ttl: None,
            allow_dirty: false,
        })),
    )?;
    assert_eq!(cite_code, 0, "{cite_out}");
    let token = cite_out
        .lines()
        .find_map(|l| l.find("⟦cite ").map(|i| l[i..].trim().to_owned()))
        .ok_or_else(|| format!("no cite token in: {cite_out}"))?;

    write_settled_flow(root, "needs-settled-3", "SVC-3")?;
    let propose_t3 = Verb::Proposal(ProposalVerb::Propose(Box::new(Propose {
        write: Write::Ticket(Ticket {
            ticket: "SVC-3".into(),
            title: "Verified handler behavior".into(),
            summary: Some(format!("Observed in {token}")),
            ..Ticket::default()
        }),
        session: Some("s-run1".into()),
        run: Some(run_id.into()),
        store: Some(Store::Tracked),
    })));
    let (p3_out, p3_code) = run_model(root, root, "s-run1", propose_t3)?;
    assert_eq!(p3_code, 0, "{p3_out}");
    let pid3 = proposal_id_from(&p3_out)?;
    let (op_out, op_code) = run_operator(
        root,
        root,
        Verb::Proposal(ProposalVerb::Accept { id: pid3 }),
    )?;
    assert_eq!(op_code, 0, "{op_out}");
    assert!(
        write_hook(root, "s-run3", "services/api/handler.rs")
            .stdout
            .is_empty()
    );

    std::fs::write(
        root.join("services/api/handler.rs"),
        "pub fn handle() -> i32 {\n    42\n}\n",
    )?;
    let stale_dirty = write_hook(root, "s-run3", "services/api/handler.rs");
    assert!(
        stale_dirty.stdout.contains("\"deny\"")
            && stale_dirty.stdout.contains("stales a settled record")
    );
    git(root, &["add", "services/api/handler.rs"])?;
    git(root, &["commit", "-q", "-m", "move cited handler"])?;
    let stale_committed = write_hook(root, "s-run3", "services/api/handler.rs");
    assert!(
        stale_committed.stdout.contains("\"deny\"")
            && stale_committed.stdout.contains("stales a settled record")
    );
    Ok(())
}

pub fn test_findings_never_settle_and_moved_subject_stales_settled() -> TestResult {
    let (dir, _ws) = make_fixture("flow-step6-settled")?;
    let root = dir.path();
    let state = root.join(".git/writfold");
    std::fs::create_dir_all(&state)?;
    std::fs::write(state.join("repos"), format!("svc {}\n", root.display()))?;
    std::fs::write(
        root.join(".writfold/kb.toml"),
        "schema = \"writfold-kb/1\"\nproposals = \"tracked\"\nsettled_from = [\"operator\", \"model\"]\n",
    )?;
    std::fs::remove_file(root.join(".writfold/skills/api-style.toml"))?;
    std::fs::remove_file(root.join(".writfold/skills/db-style.toml"))?;
    write_settled_flow(root, "needs-settled", "SVC-1")?;
    git(root, &["add", "."])?;
    git(root, &["commit", "-q", "-m", "configure settled flow"])?;
    assert_eq!(run_unwitnessed(root, root, Verb::IndexRebuild)?.1, 0);

    let run_id = start_run(root, root, "settled claim check")?;
    check_direct_model_and_gate_receipt(root, &run_id)?;
    check_cross_run_model_curation_never_settles(root, &run_id)?;
    check_operator_settled_and_moved_subject_stales(root, &run_id)
}
