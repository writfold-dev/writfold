//! Closing a run under `.writfold/runs.toml` (#245): with `close_requires`
//! a close is clean only when every requirement is met, `--incomplete
//! --note` closes on the record with what was owed, and anything else is
//! refused, as the proved `passage::pass` answers. Without the file a
//! close is unconditional, as before.
mod support;

use std::path::Path;
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::write::Write;
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_kb::write::status::SetStatus;

const POLICY: &str = "schema = \"writfold-run-policy/1\"\nclose_requires = [\"gates.met\"]\n";
const UNIT: &str = "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 30\nscope = [\"src/ledger.rs\"]\n";

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn outcome(w: &World, verb: Verb) -> TestResult<(String, u8)> {
    let mut request = w.request(verb);
    request.cwd = w.code.clone();
    Ok(match writfold_kb::run(&request) {
        Ok(output) => (output.text, output.exit),
        Err(writfold_kb::error::KbError::Refused(why)) => (why, 3),
        Err(other) => return Err(other.into()),
    })
}

fn start(w: &World) -> TestResult<String> {
    let before: Vec<String> = std::fs::read_dir(w.kb.join("runs"))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let (text, exit) = outcome(
        w,
        Verb::Write(Write::Checkpoint(Checkpoint {
            artifacts: Vec::new(),
            run: None,
            new_run: Some(NewRun {
                project: "harbor".into(),
                task: "Close me".into(),
                mode: None,
                key: None,
            }),
            note: "start".into(),
        })),
    )?;
    assert_eq!(exit, 0, "{text}");
    std::fs::read_dir(w.kb.join("runs"))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|id| !before.contains(id))
        .ok_or_else(|| "no new run".into())
}

fn close(w: &World, run: &str, note: Option<&str>, incomplete: bool) -> TestResult<(String, u8)> {
    outcome(
        w,
        Verb::Write(Write::SetStatus(SetStatus {
            target: run.into(),
            state: "closed".into(),
            by: None,
            superseded_by: None,
            note: note.map(str::to_owned),
            commit: None,
            evidence: None,
            run: None,
            repo: None,
            incomplete,
        })),
    )
}

fn sidecar(w: &World, run: &str) -> TestResult<serde_json::Value> {
    let text = std::fs::read_to_string(w.kb.join("runs").join(run).join("writfold-run.json"))?;
    Ok(serde_json::from_str(&text)?)
}

#[test]
fn without_a_policy_a_close_is_unconditional() -> TestResult {
    let w = world(&[])?;
    let run = start(&w)?;
    let (text, exit) = close(&w, &run, None, false)?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(sidecar(&w, &run)?["state"], "closed");
    assert!(sidecar(&w, &run)?.get("closed_incomplete").is_none());
    Ok(())
}

#[test]
fn close_requires_refuses_until_met_or_closed_on_the_record() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/runs.toml"), POLICY)?;
    let run = start(&w)?;
    // No gate is defined: gates.met is not met by an empty set.
    let (refused, exit) = close(&w, &run, None, false)?;
    assert_eq!(exit, 3, "{refused}");
    assert!(
        refused.contains("close_requires (@.writfold/runs.toml:2) owes: gates.met"),
        "{refused}"
    );
    assert!(refused.contains("--incomplete --note TEXT"), "{refused}");
    assert_eq!(sidecar(&w, &run)?["state"], "open");
    // The way past needs its note.
    let (bare, exit) = close(&w, &run, None, true)?;
    assert_eq!(exit, 3, "{bare}");
    assert!(bare.contains("--incomplete needs --note"), "{bare}");
    // With a gate that passes, the close is clean.
    put(&w.kb.join(".writfold/gates/unit.toml"), UNIT)?;
    let (unmet, exit) = close(&w, &run, None, false)?;
    assert_eq!(exit, 3, "an unrun gate is not met: {unmet}");
    let (ran, exit) = outcome(
        &w,
        Verb::Gate(GateVerb::Run {
            about: Vec::new(),
            id: "unit".into(),
            run: Some(run.clone()),
            repo: Some(w.code.clone()),
            record: None,
            base: None,
        }),
    )?;
    assert_eq!(exit, 0, "{ran}");
    let (closed, exit) = close(&w, &run, None, false)?;
    assert_eq!(exit, 0, "{closed}");
    assert!(sidecar(&w, &run)?.get("closed_incomplete").is_none());
    Ok(())
}

#[test]
fn incomplete_with_a_note_records_what_was_owed() -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/runs.toml"), POLICY)?;
    let run = start(&w)?;
    let (text, exit) = close(&w, &run, Some("abandoned: superseded by run-2"), true)?;
    assert_eq!(exit, 0, "{text}");
    let side = sidecar(&w, &run)?;
    assert_eq!(side["state"], "closed");
    assert_eq!(side["closed_incomplete"], true);
    let over = side["closed_over"].as_array().ok_or("closed_over")?;
    assert!(
        over.iter()
            .any(|o| o.as_str().is_some_and(|s| s.starts_with("gates.met"))),
        "{side}"
    );
    // A policy that asks for something a close cannot read the same everywhere is refused.
    put(
        &w.kb.join(".writfold/runs.toml"),
        "schema = \"writfold-run-policy/1\"\nclose_requires = [\"kb.published\"]\n",
    )?;
    let other = start(&w)?;
    let (refused, exit) = close(&w, &other, None, false)?;
    assert_eq!(exit, 3, "{refused}");
    assert!(
        refused.contains("must read the same on every clone"),
        "{refused}"
    );
    Ok(())
}
