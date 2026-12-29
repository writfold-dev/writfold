//! The ways past a guard, run, second half (#249): the delivery rows,
//! `status --set closed --incomplete`, and `guard record`, each run in a
//! fixture KB and checked against its row's `record` pattern; a waived
//! delivery check never reads `satisfied`. A coverage test lists every row
//! that is not a file edit (`kind = "edit"` rows are out of scope: they are
//! edits of `.writfold/` files, not commands; nor is `new-session`, which the
//! host starts) and the test that runs it.
#[path = "delivery_round/helpers.rs"]
mod helpers;
mod support;
mod ways_run;

use helpers::{prepare, status, withdraw};
use support::{NOW, TestResult, world};
use ways_run::{leaves, snapshot};
use writfold_kb::Verb;
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::gate::statement::Kind;
use writfold_kb::guard::check::Args;
use writfold_kb::guard::record;
use writfold_kb::guard::ways::TABLE;
use writfold_kb::hook::HookEnv;
use writfold_kb::write::Write;
use writfold_kb::write::status::SetStatus;

const WORDY: &str = "one two three four five six seven\n";
const SLACK: &str = "schema = \"writfold-delivery-mode/1\"\nmode = \"slack-summary\"\nchecks = [\"paragraphs.bounded\"]\nparagraph_words = 5\n";
const POLICY: &str = "schema = \"writfold-run-policy/1\"\nclose_requires = [\"gates.met\"]\n";
const LOOKUP: &str = "schema = \"writfold-guard-rule/1\"\nid = \"lookup\"\nevent = \"pre-tool-use\"\ncommands = [\"rg\"]\nrequire = [\"saw:shell:writfold kb find\"]\naction = \"deny\"\n";

/// Every command exercised by this file, `guard_ways_run.rs` or
/// `guard_plan_fresh.rs` (the adoption, #377).
const EXERCISED: [&str; 14] = [
    "writfold kb gate run <id>",
    "writfold kb gate waive <id> --reason TEXT --by WHO",
    "writfold kb gate attest <id> --statement TEXT --by WHO",
    "writfold kb gate set-aside FILE... --reason TEXT --by WHO",
    "writfold kb checkpoint --new-run --project P --task T --note TEXT",
    "writfold kb plan advance",
    "writfold kb plan skip --reason TEXT --by WHO",
    "writfold kb plan repin --reason TEXT --by WHO",
    "writfold kb gate run <id>",
    "writfold kb plan repin --step S --premise ID --revision R --reason TEXT --by WHO",
    "writfold kb deliver waive --check NAME --reason TEXT --by WHO",
    "writfold kb deliver withdraw --reason TEXT --by WHO",
    "writfold kb status <run> --set closed --incomplete --note TEXT",
    "writfold kb guard record --session ID (the call's flags)",
];

#[test]
fn every_row_that_is_not_an_edit_is_exercised() {
    let commands: Vec<&str> = TABLE
        .iter()
        .filter(|w| !matches!(w.kind, "edit" | "new-session"))
        .map(|w| w.command)
        .collect();
    assert_eq!(commands, EXERCISED);
}

#[test]
fn deliver_waive_and_withdraw_leave_statements() -> TestResult {
    let w = helpers::kb(&[("slack-summary.toml", SLACK)])?;
    let id = prepare(&w, "slack-summary", WORDY, NOW + 60)?;
    helpers::check(&w, &id, NOW + 120)?;
    let say = DeliverVerb::Say {
        kind: Kind::Waived,
        candidate: Some(id.clone()),
        check: "paragraphs.bounded".into(),
        text: "the channel accepts it".into(),
        by: "owner".into(),
        run: Some(helpers::RUN.into()),
        mode: None,
    };
    let before = snapshot(&w)?;
    let mut req = w.operator_request(Verb::Deliver(say));
    req.now = Some(NOW + 180);
    let (text, exit) = w.run(&req)?;
    assert_eq!(exit, 0, "{text}");
    let waived = snapshot(&w)?;
    leaves(
        "writfold kb deliver waive --check NAME --reason TEXT --by WHO",
        &before,
        &waived,
    )?;
    let (text, _) = status(&w, false)?;
    assert!(
        text.contains("[waived]") && !text.contains("[satisfied]"),
        "{text}"
    );
    let (text, exit) = withdraw(&w, &id, NOW + 240)?;
    assert_eq!(exit, 0, "{text}");
    leaves(
        "writfold kb deliver withdraw --reason TEXT --by WHO",
        &waived,
        &snapshot(&w)?,
    )?;
    Ok(())
}

#[test]
fn closing_incomplete_leaves_the_run_record() -> TestResult {
    let w = world(&[])?;
    std::fs::create_dir_all(w.kb.join(".writfold"))?;
    std::fs::write(w.kb.join(".writfold/runs.toml"), POLICY)?;
    let run = helpers::RUN;
    let close = |incomplete: bool| {
        Verb::Write(Write::SetStatus(SetStatus {
            target: run.into(),
            state: "closed".into(),
            by: None,
            superseded_by: None,
            note: incomplete.then(|| "abandoned: superseded".to_owned()),
            commit: None,
            evidence: None,
            run: None,
            repo: None,
            incomplete,
        }))
    };
    let mut request = w.request(close(false));
    request.cwd = w.code.clone();
    assert!(
        writfold_kb::run(&request).is_err(),
        "refused without a way past"
    );
    let before = snapshot(&w)?;
    request.verb = close(true);
    let out = writfold_kb::run(&request)?;
    assert_eq!(out.exit, 0, "{}", out.text);
    let after = snapshot(&w)?;
    let hit = leaves(
        "writfold kb status <run> --set closed --incomplete --note TEXT",
        &before,
        &after,
    )?;
    let side: serde_json::Value = serde_json::from_slice(&after[&hit[0]])?;
    assert_eq!(side["closed_incomplete"], true, "{side}");
    Ok(())
}

#[test]
fn guard_record_leaves_the_session_ledger() -> TestResult {
    let w = world(&[])?;
    std::fs::create_dir_all(w.kb.join(".writfold/guards"))?;
    std::fs::write(w.kb.join(".writfold/guards/lookup.toml"), LOOKUP)?;
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    };
    let args = Args {
        kind: Some("shell".into()),
        command: Some("writfold kb find thing".into()),
        session: Some("s1".into()),
        cwd: Some(w.code.display().to_string()),
        ..Args::default()
    };
    let before = snapshot(&w)?;
    let out = record::run(&args, &env);
    assert_eq!(out.exit, 0, "{}", out.stderr);
    leaves(
        "writfold kb guard record --session ID (the call's flags)",
        &before,
        &snapshot(&w)?,
    )?;
    Ok(())
}
