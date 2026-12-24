//! The route guards publication, not applicability. A run-record gate is
//! still about its window, not the step that happened to be current.
use super::super::{ORIGINAL, REVISED, RUN, advance, check, files, parent, planned_with, revise};
use super::{capture, close, stale};
use crate::checklist;
use crate::support::{TestResult, World, world};
use serde_json::json;
use std::fs;
use writfold_kb::Verb;
use writfold_kb::gate::checklist::Outcome;
use writfold_kb::gate::statement::Kind;
use writfold_kb::gate::{GateVerb, Say};
use writfold_kb::plan::PlanVerb;
use writfold_kb::write::Write;
use writfold_kb::write::status::SetStatus;

fn gate(w: &World, id: &str, record: Option<&str>) -> Verb {
    Verb::Gate(GateVerb::Run {
        about: Vec::new(),
        id: id.into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        record: record.map(str::to_owned),
        base: None,
    })
}

fn say(w: &World, id: &str, kind: Kind) -> Verb {
    Verb::Gate(GateVerb::Say(Say {
        about: Vec::new(),
        id: id.into(),
        kind,
        text: "checked by hand".into(),
        by: "owner".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    }))
}

fn records() -> TestResult<World> {
    let w = world(&[])?;
    let gates = w.kb.join(".writfold/gates");
    fs::create_dir_all(&gates)?;
    for id in ["backfill", "other"] {
        fs::write(
            gates.join(format!("{id}.toml")),
            format!(
                r#"schema = "writfold-gate/1"
id = "{id}"
version = 1
class = "run-record"
require = ["research.backfilled"]
"#
            ),
        )?;
    }
    // Every command, including close_requires, can locate the subject.
    let sidecar =
        json!({"schema":"writfold-run/1", "run_id":RUN, "state":"open", "worktree":w.code});
    fs::write(
        w.kb.join(format!("runs/{RUN}/writfold-run.json")),
        sidecar.to_string(),
    )?;
    fs::write(
        w.kb.join(".writfold/runs.toml"),
        "schema = \"writfold-run-policy/1\"\nclose_requires = [\"step.met\"]\n",
    )?;
    let w = planned_with(w, " backfill other")?;
    let ticket = w.kb.join("ktlo/2026/hbr-101-slow-ledger-flush.md");
    fs::write(
        &ticket,
        format!("{}\nNew finding.\n", fs::read_to_string(&ticket)?),
    )?;
    Ok(w)
}

fn pass(w: &World) -> TestResult {
    check(&w.request(gate(w, "backfill", None)), 0)?;
    check(&w.request(say(w, "other", Kind::Waived)), 0)
}

#[test]
fn same_current_revision_blocks_preflight_receipt_waiver_and_clean_close() -> TestResult {
    for case in ["receipt", "waiver", "close"] {
        let w = records()?;
        let delayed = match case {
            "receipt" => gate(&w, "backfill", None),
            "waiver" => say(&w, "other", Kind::Waived),
            _ => {
                pass(&w)?;
                close()
            }
        };
        let old = parent(&w, ORIGINAL)?;
        let winner = capture(&w, revise(&old, REVISED))?;
        stale(&w, delayed.clone(), &winner)?;
        parent(&w, REVISED)?;
        check(&w.request(delayed), 0)?;
    }
    Ok(())
}

#[test]
fn equal_windows_reuse_records_but_closing_the_new_first_step_moves_the_boundary() -> TestResult {
    let w = records()?;
    pass(&w)?;
    let old = parent(&w, ORIGINAL)?;
    let swap = revise(&old, ["build", "work", "check", "ship"]);
    check(&w.request(swap), 0)?;
    let status = Verb::Plan(PlanVerb::Status {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        gates: false,
    });
    let (text, exit) = w.run(&w.request(status))?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("change#1/build [current] met: backfill [satisfied], other [waived]"),
        "{text}"
    );
    let (text, exit) = w.run(&w.request(advance()))?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("change#1/build [done] backfill [satisfied], other [waived]"),
        "{text}"
    );
    assert!(
        text.contains("change#1/work [current] owes: backfill [stale], other [open]"),
        "{text}"
    );
    check(&w.request(advance()), 3)?;
    check(&w.request(gate(&w, "backfill", None)), 2)?;
    Ok(())
}

#[test]
fn unresolved_route_cannot_supply_a_window_but_allows_an_explicit_unfinished_close() -> TestResult {
    let w = records()?;
    pass(&w)?;
    let broken =
        w.kb.join(format!("runs/{RUN}/plan/revise-{}.json", "a".repeat(64)));
    fs::write(&broken, "{}")?;
    let before = files(&w)?;
    for verb in [
        gate(&w, "backfill", None),
        say(&w, "other", Kind::Waived),
        close(),
    ] {
        check(&w.request(verb), 3)?;
        assert_eq!(before, files(&w)?);
    }
    let unfinished = Verb::Write(Write::SetStatus(SetStatus {
        target: RUN.into(),
        state: "closed".into(),
        incomplete: true,
        note: Some("stop until the history is reconciled".into()),
        ..SetStatus::default()
    }));
    check(&w.request(unfinished), 0)?;
    assert_eq!(fs::read_to_string(broken)?, "{}");
    Ok(())
}

#[test]
fn an_unresolved_route_does_not_block_repository_or_record_evidence() -> TestResult {
    let w = records()?;
    checklist::define(&w.kb)?;
    pass(&w)?;
    let covered = checklist::cover(&w, "errors", Outcome::Supported, &["gate:backfill"])?;
    assert!(
        covered.text.contains("errors [supported]"),
        "{}",
        covered.text
    );
    let broken =
        w.kb.join(format!("runs/{RUN}/plan/revise-{}.json", "b".repeat(64)));
    fs::write(&broken, "{}")?;
    check(&w.request(gate(&w, "unit", None)), 0)?;
    let (text, exit) = w.run(&w.request(gate(&w, "unit", Some("HBR-101"))))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("record=HBR-101@"), "{text}");
    let (text, exit) = w.run(&w.request(say(&w, "review", Kind::Waived)))?;
    assert_eq!(exit, 0, "{text}");
    for part in [
        "review [waived]",
        "errors [stale]",
        "run-record evidence unavailable",
        "revision",
    ] {
        assert!(text.contains(part), "{text}");
    }
    assert!(!text.contains("next: writfold kb plan"), "{text}");
    fs::remove_file(broken)?;
    // After reconciliation and a new revision the record remains visible,
    // and its receipt has not displaced the repository's independent pass.
    let old = parent(&w, ORIGINAL)?;
    check(&w.request(revise(&old, REVISED)), 0)?;
    let status = Verb::Gate(GateVerb::Status {
        about: Vec::new(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    });
    let (text, _) = w.run(&w.request(status))?;
    assert!(text.contains("record=HBR-101@"), "{text}");
    fs::write(
        w.kb.join(".writfold/runs.toml"),
        "schema = \"writfold-run-policy/1\"\nclose_requires = [\"gate:unit\"]\n",
    )?;
    check(&w.request(close()), 0)
}
