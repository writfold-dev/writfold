//! Test bodies for followed flows (#1883), similar places (#1884), and
//! `applies_to` guidelines (#1885).
use super::helpers::{
    TestResult, append_read, append_search, append_skill_load, make_fixture, write_hook,
};
use std::path::Path;
use writfold_core::followed::{Actor, Entry, StepMark, Transition};
use writfold_kb::guard::{
    flow_verb::{Action, Args, Shown, run as flow_run},
    followed, ledger, similar,
};

fn run_flow(root: &Path, session: &str, action: Action) -> Shown {
    flow_run(&Args {
        action,
        session: Some(session.into()),
        kb: Some(root.to_path_buf()),
        cwd: root.to_path_buf(),
        ..Args::default()
    })
}

fn check_prompt_entries(ws: &writfold_kb::workspace::Workspace, root: &Path) -> TestResult {
    let plain = followed::on_prompt(
        ws,
        root,
        "s-plain",
        "explain the architecture",
        None,
        Actor::Operator,
    )?;
    assert_eq!(
        (plain.entry, plain.status_line.as_str()),
        (Entry::None, "flow: none")
    );

    let named = followed::on_prompt(
        ws,
        root,
        "s-named",
        "/change update api",
        None,
        Actor::Operator,
    )?;
    assert_eq!(
        (named.entry, named.flow.as_deref()),
        (Entry::Named, Some("change"))
    );

    let open = followed::on_prompt(
        ws,
        root,
        "s-open",
        "continue",
        Some("change"),
        Actor::Operator,
    )?;
    assert_eq!(
        (open.entry, open.flow.as_deref()),
        (Entry::OpenRun, Some("change"))
    );

    let matched = followed::on_prompt(
        ws,
        root,
        "s-match",
        "please fix the handler",
        None,
        Actor::Operator,
    )?;
    assert_eq!(
        (matched.entry, matched.flow.as_deref()),
        (Entry::Matched, Some("change"))
    );
    assert!(matched.notice.contains("matched"), "{}", matched.notice);
    let left = followed::on_prompt(ws, root, "s-match", "none", None, Actor::Operator)?;
    assert_eq!(
        (left.entry, left.status_line.as_str()),
        (Entry::None, "flow: none")
    );
    Ok(())
}

pub fn test_ways_into_flow() -> TestResult {
    let (dir, ws) = make_fixture("flow-ways")?;
    let root = dir.path();
    check_prompt_entries(&ws, root)?;

    let enter = run_flow(
        root,
        "s-model",
        Action::Enter {
            flow_id: "change".into(),
            actor: Actor::Model,
        },
    );
    assert_eq!(enter.exit, 0, "{}", enter.stderr);

    let model_leave = run_flow(
        root,
        "s-model",
        Action::Leave {
            actor: Actor::Model,
        },
    );
    assert_eq!(model_leave.exit, 2);
    assert!(model_leave.stderr.contains("only the operator"));

    let op_leave = run_flow(
        root,
        "s-model",
        Action::Leave {
            actor: Actor::Operator,
        },
    );
    assert_eq!((op_leave.exit, op_leave.stdout.trim()), (0, "flow: none"));

    assert_eq!(
        followed::on_effect(&ws, root, "s-eff", "services/special/job.rs").as_deref(),
        Some("change")
    );
    assert!(followed::transition(&ws, "s-eff", None, Entry::None, Actor::Model).is_err());
    assert_eq!(
        followed::transition(&ws, "s-eff", None, Entry::None, Actor::Operator)?,
        Transition::Leave
    );
    Ok(())
}

pub fn test_pipeline_and_account() -> TestResult {
    let (dir, ws) = make_fixture("flow-pipeline")?;
    let root = dir.path();
    let sid = "s-pipe";
    followed::transition(&ws, sid, Some("change"), Entry::Named, Actor::Operator)?;
    followed::record_step(&ws, sid, "research", "did")?;

    let flows = writfold_kb::guard::flow_text::flows(&ws, root);
    let flow = flows
        .iter()
        .find(|f| f.id == "change")
        .ok_or("missing flow")?;
    let state = followed::load(&ws, sid);
    let derived = followed::derive_steps(flow, &state);
    assert!(derived[0].live && derived[0].stands);
    assert_eq!(
        (derived[0].mark, derived[1].mark, derived[2].mark),
        (StepMark::Met, StepMark::Current, StepMark::Pending)
    );

    let line = followed::format_pipeline(flow, &state, Some((2, 4, "tests")));
    assert_eq!(line, "change  ✓ research  ▸ change 2/4: tests  ○ deliver");
    assert!(!followed::admit(false, flow, &state, &["research".into()]).0);
    assert!(followed::admit(true, flow, &state, &["research".into()]).0);

    followed::record_step(&ws, sid, "research", "moved")?;
    let state_moved = followed::load(&ws, sid);
    let derived_moved = followed::derive_steps(flow, &state_moved);
    assert_eq!(
        (derived_moved[0].mark, derived_moved[1].mark),
        (StepMark::Current, StepMark::Pending)
    );
    assert!(!followed::format_pipeline(flow, &state_moved, None).contains("✓ research"));
    let (after_move, missing) = followed::admit(true, flow, &state_moved, &["research".into()]);
    assert!(!after_move);
    assert_eq!(missing, vec!["research".to_owned()]);

    let account = followed::end_account(&ws, root, sid, &["unit: pass".into()]);
    assert!(
        (8..=12).contains(&account.lines().count()),
        "account:\n{account}"
    );
    assert!(
        account.contains("flow: change")
            && account.contains("steps owed: research")
            && account.contains("unchecked:")
    );
    Ok(())
}

pub fn test_similar_places() -> TestResult {
    let (dir, ws) = make_fixture("flow-similar")?;
    let root = dir.path();
    let sid = "s-sim";
    let ledger_path = ledger::path(&ws, sid).ok_or("no ledger path")?;

    let c_missing = similar::check(
        &ws,
        root,
        sid,
        &similar::parse("similar svc:services/api/missing.rs:1-2")?,
    );
    assert!(!c_missing.accepted() && c_missing.message.contains("does not exist"));

    let s_ok = similar::parse("similar svc:services/api/handler.rs:1-2")?;
    let c_no_hit = similar::check(&ws, root, sid, &s_ok);
    assert!(!c_no_hit.accepted() && c_no_hit.message.contains("not among the hits"));

    append_search(
        &ledger_path,
        root,
        sid,
        100,
        &["services/api/handler.rs".into()],
        false,
    )?;
    let c_unread = similar::check(&ws, root, sid, &s_ok);
    assert!(!c_unread.accepted() && c_unread.message.contains("not read in this run"));

    append_read(&ledger_path, root, sid, "services/api/handler.rs", 101)?;
    let c_ok = similar::check(&ws, root, sid, &s_ok);
    assert!(c_ok.accepted() && !c_ok.message.to_lowercase().contains("relevant"));

    std::fs::write(
        root.join("services/api/handler.rs"),
        "pub fn handle() -> i32 {\n    99\n}\n",
    )?;
    let c_stale = similar::check(&ws, root, sid, &s_ok);
    assert!(!c_stale.accepted() && c_stale.message.contains("bytes changed"));

    assert!(!similar::check(&ws, root, sid, &similar::parse("none similar")?).accepted());
    assert!(
        similar::check(
            &ws,
            root,
            sid,
            &similar::parse("none similar brand new transport")?
        )
        .accepted()
    );

    append_search(&ledger_path, root, sid, 102, &[], true)?;
    let c_nf = similar::check(&ws, root, sid, &similar::parse("none found")?);
    assert!(c_nf.accepted() && c_nf.partial && c_nf.message.contains("partial"));
    Ok(())
}

pub fn test_guidelines_applies_to() -> TestResult {
    let (dir, ws) = make_fixture("flow-guidelines")?;
    let root = dir.path();
    let sid = "s-guide";
    let ledger_path = ledger::path(&ws, sid).ok_or("no ledger path")?;

    let deny_api = write_hook(root, sid, "services/api/handler.rs");
    assert!(deny_api.stdout.contains("\"deny\"") && deny_api.stdout.contains("api-style"));
    let deny_db = write_hook(root, sid, "services/db/query.rs");
    assert!(deny_db.stdout.contains("\"deny\"") && deny_db.stdout.contains("db-style"));

    append_skill_load(&ledger_path, root, sid, "api-style", 201)?;
    assert!(
        write_hook(root, sid, "services/api/handler.rs")
            .stdout
            .is_empty()
    );
    let still_deny_db = write_hook(root, sid, "services/db/query.rs");
    assert!(still_deny_db.stdout.contains("\"deny\"") && still_deny_db.stdout.contains("db-style"));

    std::fs::write(
        root.join(".writfold/skills/api-style.toml"),
        "schema = \"writfold-skill/1\"\nid = \"api-style\"\napplies_to = [\"services/api/**\"]\ninstructions = \"always validate inputs v2\"\n",
    )?;
    let reowed = write_hook(root, sid, "services/api/handler.rs");
    assert!(reowed.stdout.contains("\"deny\"") && reowed.stdout.contains("changed"));

    let cov = writfold_kb::lint::flow::guideline_coverage(root, root);
    assert!(
        cov.diagnostics.iter().any(
            |d| d.code == "guideline.uncovered" && d.message.contains("services/misc/other.rs")
        )
    );

    std::fs::write(
        root.join(".writfold/flows/change.toml"),
        "schema = \"writfold-flow/1\"\nid = \"change\"\nno_guideline_for = [\"services/misc/**\", \"checks/**\"]\n",
    )?;
    let cov_after = writfold_kb::lint::flow::guideline_coverage(root, root);
    assert!(
        !cov_after
            .diagnostics
            .iter()
            .any(|d| d.message.contains("services/misc/other.rs"))
    );
    Ok(())
}
