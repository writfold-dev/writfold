//! `status --set closed --idle AGE` (#246): the idle runs that a single
//! close would close clean are closed, each as its own write; a run that
//! owes something is skipped and shown with what it owes; a dry run
//! writes nothing; without `close_requires` the verb is refused.
mod support;

use std::path::Path;
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::write::Write;
use writfold_kb::write::close_idle::CloseIdle;
use writfold_kb::write::run::{Checkpoint, NewRun};

const POLICY: &str = "schema = \"writfold-run-policy/1\"\nclose_requires = [\"gates.met\"]\n";
const UNIT: &str = "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 30\nscope = [\"src/ledger.rs\"]\n";
const LATER: i64 = NOW + 30 * 86_400;

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn outcome(w: &World, verb: Verb, now: i64) -> TestResult<(String, u8)> {
    let mut request = w.request(verb);
    request.cwd = w.code.clone();
    request.now = Some(now);
    Ok(match writfold_kb::run(&request) {
        Ok(output) => (output.text, output.exit),
        Err(writfold_kb::error::KbError::Refused(why)) => (why, 3),
        Err(other) => return Err(other.into()),
    })
}

fn start(w: &World, task: &str) -> TestResult<String> {
    let before = runs(w)?;
    let (text, exit) = outcome(
        w,
        Verb::Write(Write::Checkpoint(Checkpoint {
            artifacts: Vec::new(),
            run: None,
            new_run: Some(NewRun {
                project: "harbor".into(),
                task: task.into(),
                mode: None,
                key: None,
            }),
            note: "start".into(),
        })),
        NOW,
    )?;
    assert_eq!(exit, 0, "{text}");
    runs(w)?
        .into_iter()
        .find(|r| !before.contains(r))
        .ok_or_else(|| "no run".into())
}

fn runs(w: &World) -> TestResult<Vec<String>> {
    Ok(writfold_kb::runs::list_dirs(&w.kb)?
        .into_iter()
        .map(|(id, _)| id)
        .collect())
}

fn state(w: &World, run: &str) -> TestResult<String> {
    let dir = writfold_kb::runs::dir_of(&w.kb, run);
    let legacy = std::fs::read_to_string(w.kb.join(&dir).join("writfold-run.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["state"].as_str().map(str::to_owned));
    let folded = writfold_kb::runs::state::fold_dir(&w.kb, &dir, legacy.as_deref());
    Ok(folded.word().to_owned())
}

fn idle(w: &World, dry_run: bool) -> TestResult<(String, u8)> {
    outcome(
        w,
        Verb::Write(Write::CloseIdle(CloseIdle {
            age: "14d".into(),
            project: None,
            note: "idle 14d, requirements met".into(),
            dry_run,
        })),
        LATER,
    )
}

#[test]
fn only_the_idle_runs_that_close_clean_are_closed() -> TestResult {
    let w = world(&[])?;
    let (refused, exit) = idle(&w, false)?;
    assert_eq!(exit, 3, "{refused}");
    assert!(refused.contains("--idle needs close_requires"), "{refused}");

    put(&w.kb.join(".writfold/runs.toml"), POLICY)?;
    put(&w.kb.join(".writfold/gates/unit.toml"), UNIT)?;
    let clean = start(&w, "clean")?;
    let owing = start(&w, "owing")?;
    let (ran, exit) = outcome(
        &w,
        Verb::Gate(GateVerb::Run {
            id: "unit".into(),
            run: Some(clean.clone()),
            repo: Some(w.code.clone()),
            record: None,
            base: None,
        }),
        NOW,
    )?;
    assert_eq!(exit, 0, "{ran}");

    let (dry, exit) = idle(&w, true)?;
    assert_eq!(exit, 0, "{dry}");
    assert!(dry.contains("would close"), "{dry}");
    assert!(dry.contains("dry run; nothing was written"), "{dry}");
    assert_eq!(state(&w, &clean)?, "open", "a dry run writes nothing");

    let (done, exit) = idle(&w, false)?;
    assert_eq!(exit, 0, "{done}");
    assert_eq!(state(&w, &clean)?, "closed");
    assert_eq!(
        state(&w, &owing)?,
        "open",
        "a run that owes something is skipped"
    );
    assert!(done.contains("owes: gates.met"), "{done}");
    Ok(())
}
