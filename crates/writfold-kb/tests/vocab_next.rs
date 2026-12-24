//! `kb vocab next ID` (#313): the changes a record may take now. Every
//! step printed is one `status --set` takes and no other is; the gates an
//! edge needs show their standing for this record; a record in a final
//! state has no step; a record with no lifecycle is unknown, not empty.
mod support;

use support::vocab::{asset, put, put_asset, put_kind};
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::write::Write;
use writfold_kb::write::status::SetStatus;

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const LIFE: &str = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"planned\", \"active\", \"deprecated\", \"retired\"]\nedges = [\"planned -> active\", \"active -> deprecated\", \"deprecated -> retired\"]\npast = [\"active -> retired\"]\nfinal = [\"retired\"]\n\n[needs]\n\"deprecated -> retired\" = [\"gate:decommission\"]\n";

fn declared() -> TestResult<World> {
    let w = world(&[])?;
    put(&w, ".writfold/vocabulary/lifecycles/svc.toml", LIFE)?;
    put_kind(&w, "service", "lifecycle = \"svc\"\n")?;
    put_kind(&w, "worker", "is_a = \"service\"\n")?;
    put_kind(&w, "plain", "")?;
    let gate = "schema = \"writfold-gate/1\"\nid = \"decommission\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 60\nscope = [\"src/ledger.rs\"]\n";
    put(&w, ".writfold/gates/decommission.toml", gate)?;
    for (id, kind, state) in [
        ("s-planned", "service", "planned"),
        ("s-active", "service", "active"),
        ("s-dep", "service", "deprecated"),
        ("s-gone", "service", "retired"),
        ("w-active", "worker", "active"),
        ("p-1", "plain", "active"),
    ] {
        put_asset(&w, id, kind, state)?;
    }
    Ok(w)
}

fn next(w: &World, id: &str) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::VocabNext {
        id: id.into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    });
    request.cwd.clone_from(&w.code);
    w.run(&request)
}

fn steps(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("step ")).collect()
}

#[test]
fn a_clean_edge_is_listed_with_the_command_to_take_it() -> TestResult {
    let w = declared()?;
    let (text, exit) = next(&w, "s-planned")?;
    assert_eq!(exit, 0, "{text}");
    let rows = steps(&text);
    assert_eq!(rows.len(), 1, "{text}");
    assert!(
        rows[0].starts_with(
            "step s-planned [clean] planned -> active @.writfold/vocabulary/lifecycles/svc.toml:"
        ),
        "{text}"
    );
    assert!(
        text.contains("  next: writfold kb status s-planned --set active\n"),
        "{text}"
    );
    assert!(
        !text.contains("needs:"),
        "a clean edge with no gate needs nothing: {text}"
    );
    Ok(())
}

#[test]
fn a_past_edge_needs_a_note() -> TestResult {
    let w = declared()?;
    let (text, _) = next(&w, "s-active")?;
    let rows = steps(&text);
    assert_eq!(rows.len(), 2, "{text}");
    assert!(rows[0].contains("[clean] active -> deprecated"), "{text}");
    assert!(rows[1].contains("[on-record] active -> retired"), "{text}");
    assert!(
        text.contains("  next: writfold kb status s-active --set retired --note TEXT\n"),
        "{text}"
    );
    assert!(
        text.contains("  needs: a note: --note TEXT [--by WHO], taken on the record"),
        "{text}"
    );
    // No edge to planned or to itself is listed.
    assert!(
        !text.contains("-> planned") && !text.contains("-> active"),
        "{text}"
    );
    Ok(())
}

fn record_run(w: &World) -> TestResult<(String, u8)> {
    let verb = GateVerb::Run {
        about: Vec::new(),
        id: "decommission".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        record: Some("s-dep".into()),
        base: None,
    };
    let mut request = w.request(Verb::Gate(verb));
    request.now = Some(NOW);
    w.run(&request)
}

#[test]
fn a_gated_edge_shows_whether_it_has_a_current_receipt() -> TestResult {
    let w = declared()?;
    let (text, exit) = next(&w, "s-dep")?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("  needs: gate:decommission [open] for s-dep\n"),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "  next: writfold kb gate run decommission --record s-dep --run {RUN}\n"
        )),
        "{text}"
    );
    assert!(
        text.contains("  next: writfold kb status s-dep --set retired\n"),
        "{text}"
    );
    let (done, code) = record_run(&w)?;
    assert_eq!(code, 0, "{done}");
    let (text, _) = next(&w, "s-dep")?;
    assert!(
        text.contains("  needs: gate:decommission [met] for s-dep\n"),
        "{text}"
    );
    assert!(!text.contains("gate run decommission"), "{text}");
    Ok(())
}

#[test]
fn a_final_state_has_no_step() -> TestResult {
    let w = declared()?;
    let (text, exit) = next(&w, "s-gone")?;
    assert_eq!(exit, 0, "{text}");
    assert!(steps(&text).is_empty(), "{text}");
    assert!(
        text.contains("retired is final: nothing leaves it"),
        "{text}"
    );
    assert!(text.contains(" steps=0 "), "{text}");
    assert!(!text.contains("answer=unknown"), "{text}");
    Ok(())
}

#[test]
fn a_subkind_takes_the_lifecycle_of_its_parent() -> TestResult {
    let w = declared()?;
    let (text, exit) = next(&w, "w-active")?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(steps(&text).len(), 2, "{text}");
    assert!(text.contains("lifecycle svc"), "{text}");
    Ok(())
}

#[test]
fn a_record_with_no_lifecycle_is_unknown_not_empty() -> TestResult {
    let w = declared()?;
    let (text, exit) = next(&w, "p-1")?;
    assert_eq!(exit, 2, "{text}");
    assert!(
        text.contains("answer=unknown reason=no-lifecycle"),
        "{text}"
    );
    assert!(steps(&text).is_empty(), "{text}");
    let (text, exit) = next(&w, "no-such-record")?;
    assert_eq!(exit, 2, "{text}");
    assert!(text.contains("answer=unknown"), "{text}");
    Ok(())
}

#[test]
fn without_a_vocabulary_it_is_unknown() -> TestResult {
    let w = world(&[])?;
    let (text, exit) = next(&w, "harbor-api")?;
    assert_eq!(exit, 2, "{text}");
    assert!(
        text.contains("answer=unknown reason=no-vocabulary"),
        "{text}"
    );
    Ok(())
}

/// Whether `status --set` takes `state` for `s-active`, with or without a
/// note; the record is put back afterwards.
fn taken(w: &World, state: &str) -> TestResult<bool> {
    let mut any = false;
    for note in [None, Some("because")] {
        let write = Write::SetStatus(SetStatus {
            target: "s-active".into(),
            state: state.into(),
            note: note.map(str::to_owned),
            run: Some(RUN.into()),
            ..SetStatus::default()
        });
        let mut request = w.request(Verb::Write(write));
        request.cwd.clone_from(&w.code);
        any = any || writfold_kb::run(&request).is_ok();
        let original = asset("s-active", "service", "active");
        std::fs::write(w.kb.join("inventory/assets/s-active.json"), original)?;
    }
    Ok(any)
}

#[test]
fn every_step_listed_is_taken_by_status_set_and_no_other() -> TestResult {
    let w = declared()?;
    let (text, _) = next(&w, "s-active")?;
    let listed: Vec<&str> = steps(&text)
        .iter()
        .filter_map(|l| l.split(" -> ").nth(1))
        .filter_map(|l| l.split(' ').next())
        .collect();
    assert_eq!(listed, ["deprecated", "retired"], "{text}");
    // "active" is where it is: `status --set` says "already active" and changes nothing.
    for state in ["planned", "deprecated", "retired"] {
        assert_eq!(taken(&w, state)?, listed.contains(&state), "{state}");
    }
    Ok(())
}
