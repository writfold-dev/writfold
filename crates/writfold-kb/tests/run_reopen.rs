//! Reopening a run on the record (#271): `status RUN --set open` on a closed
//! run needs `--note TEXT [--by WHO]` and keeps the close; a keyed run
//! reopens only when no other open run carries the key; `--set` to the
//! state the run has writes nothing. Reopened, refused or unwritten is
//! `life::change`'s answer over `runs::way` (law T).
mod support;

use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_kb::write::status::SetStatus;

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const KEY: &str = "proposal/2026-12-01-reopen";

fn set(
    w: &World,
    run: &str,
    to: &str,
    (note, by): (Option<&str>, Option<&str>),
) -> TestResult<(String, u8)> {
    let verb = Verb::Write(Write::SetStatus(SetStatus {
        target: run.into(),
        state: to.into(),
        note: note.map(str::to_owned),
        by: by.map(str::to_owned),
        ..SetStatus::default()
    }));
    Ok(match writfold_kb::run(&w.request(verb)) {
        Ok(output) => (output.text, output.exit),
        Err(writfold_kb::error::KbError::Refused(why)) => (why, 3),
        Err(other) => return Err(other.into()),
    })
}

fn path(w: &World, run: &str) -> std::path::PathBuf {
    w.kb.join("runs").join(run).join("writfold-run.json")
}

fn side(w: &World, run: &str) -> TestResult<serde_json::Value> {
    Ok(serde_json::from_str(&std::fs::read_to_string(path(
        w, run,
    ))?)?)
}

fn text_of(w: &World, verb: Verb, json: bool) -> TestResult<String> {
    let mut request = w.request(verb);
    request.json = json;
    Ok(writfold_kb::run(&request)?.text)
}

fn runs(w: &World, json: bool) -> TestResult<String> {
    let verb = Verb::Runs {
        open: false,
        project: None,
        plan: false,
        key: None,
    };
    text_of(w, verb, json)
}

fn keyed(w: &World) -> TestResult<String> {
    let before: Vec<_> = std::fs::read_dir(w.kb.join("runs"))?
        .flatten()
        .map(|e| e.file_name())
        .collect();
    let verb = Verb::Write(Write::Checkpoint(Checkpoint {
        artifacts: Vec::new(),
        run: None,
        new_run: Some(NewRun {
            project: "harbor".into(),
            task: "Reopen".into(),
            mode: None,
            key: Some(KEY.into()),
        }),
        note: "start".into(),
    }));
    writfold_kb::run(&w.request(verb))?;
    let made = std::fs::read_dir(w.kb.join("runs"))?
        .flatten()
        .map(|e| e.file_name())
        .find(|n| !before.contains(n))
        .ok_or("no run")?;
    Ok(made.to_string_lossy().into_owned())
}

#[test]
fn a_reopen_needs_its_note_and_keeps_the_close() -> TestResult {
    let w = world(&[])?;
    let (closed, exit) = set(&w, RUN, "closed", (Some("done for now"), None))?;
    assert_eq!(exit, 0, "{closed}");
    let before = std::fs::read(path(&w, RUN))?;
    let (refused, exit) = set(&w, RUN, "open", (None, None))?;
    assert_eq!(exit, 3, "{refused}");
    assert!(refused.contains("is closed (2026-11-11T"), "{refused}");
    assert!(refused.contains("done for now"), "{refused}");
    assert!(refused.contains("--note TEXT [--by WHO]"), "{refused}");
    assert_eq!(std::fs::read(path(&w, RUN))?, before, "nothing written");

    let (opened, exit) = set(
        &w,
        RUN,
        "open",
        (Some("review found a missed case"), Some("owner")),
    )?;
    assert_eq!(exit, 0, "{opened}");
    let side = side(&w, RUN)?;
    assert_eq!(side["state"], "open");
    assert_eq!(side["closed_note"], "done for now");
    assert!(side["closed"].is_string());
    assert_eq!(side["reopened_note"], "review found a missed case");
    assert_eq!(side["reopened_by"], "owner");
    assert!(side["reopened"].is_string());
    for shown in [runs(&w, false)?, opened] {
        assert!(
            shown.contains("reopened: review found a missed case (was closed 2026-11-11T"),
            "{shown}"
        );
    }
    let resumed = text_of(
        &w,
        Verb::Resume {
            run: Some(RUN.into()),
        },
        false,
    )?;
    assert!(
        resumed.contains("reopened: review found a missed case"),
        "{resumed}"
    );
    let json = runs(&w, true)?;
    assert!(json.contains("\"reopened\":{\"at\":"), "{json}");
    assert!(
        json.contains("\"note\":\"review found a missed case\""),
        "{json}"
    );

    // A later close writes the close anew and leaves the reopen.
    let (again, exit) = set(&w, RUN, "closed", (Some("really done"), None))?;
    assert_eq!(exit, 0, "{again}");
    let side = self::side(&w, RUN)?;
    assert_eq!(side["state"], "closed");
    assert_eq!(side["closed_note"], "really done");
    assert_eq!(side["reopened_note"], "review found a missed case");
    assert_eq!(side["reopened_by"], "owner");
    Ok(())
}

#[test]
fn a_state_the_run_has_is_not_written() -> TestResult {
    let w = world(&[])?;
    let (already, exit) = set(&w, RUN, "open", (None, None))?;
    assert_eq!(exit, 0, "{already}");
    assert!(already.contains("already open"), "{already}");
    assert!(!path(&w, RUN).exists(), "nothing written");
    set(&w, RUN, "closed", (Some("first"), None))?;
    let bytes = std::fs::read(path(&w, RUN))?;
    let (second, exit) = set(&w, RUN, "closed", (Some("second"), None))?;
    assert_eq!(exit, 0, "{second}");
    assert!(second.contains("already closed"), "{second}");
    assert_eq!(std::fs::read(path(&w, RUN))?, bytes, "bytes unchanged");
    Ok(())
}

#[test]
fn a_key_held_by_an_open_run_refuses_the_reopen() -> TestResult {
    let w = world(&[])?;
    let first = keyed(&w)?;
    assert_eq!(set(&w, &first, "closed", (None, None))?.1, 0);
    let second = keyed(&w)?;
    assert_ne!(first, second);
    let before = std::fs::read(path(&w, &first))?;
    let (refused, exit) = set(&w, &first, "open", (Some("again"), None))?;
    assert_eq!(exit, 3, "{refused}");
    assert!(
        refused.contains(&second) && refused.contains(KEY),
        "{refused}"
    );
    assert_eq!(std::fs::read(path(&w, &first))?, before);
    // Once the holder is closed the key is free.
    assert_eq!(set(&w, &second, "closed", (None, None))?.1, 0);
    let (opened, exit) = set(&w, &first, "open", (Some("again"), None))?;
    assert_eq!(exit, 0, "{opened}");
    assert_eq!(side(&w, &first)?["state"], "open");
    Ok(())
}

#[test]
fn close_requires_is_not_asked_on_a_reopen() -> TestResult {
    let w = world(&[])?;
    let policy = w.kb.join(".writfold/runs.toml");
    std::fs::create_dir_all(policy.parent().ok_or("parent")?)?;
    std::fs::write(
        &policy,
        "schema = \"writfold-run-policy/1\"\nclose_requires = [\"gates.met\"]\n",
    )?;
    let (refused, exit) = set(&w, RUN, "closed", (None, None))?;
    assert_eq!(exit, 3, "{refused}");
    let mut request = w.request(Verb::Write(Write::SetStatus(SetStatus {
        target: RUN.into(),
        state: "closed".into(),
        note: Some("unfinished".into()),
        incomplete: true,
        ..SetStatus::default()
    })));
    request.cwd = w.code.clone();
    writfold_kb::run(&request)?;
    let (opened, exit) = set(&w, RUN, "open", (Some("back to it"), None))?;
    assert_eq!(exit, 0, "{opened}");
    let side = side(&w, RUN)?;
    assert_eq!(side["state"], "open");
    assert_eq!(side["closed_incomplete"], true);
    Ok(())
}

#[test]
fn an_older_binary_reads_the_state_past_the_new_keys() -> TestResult {
    // The state is read from `state` alone; unknown keys are not read.
    let w = world(&[])?;
    set(&w, RUN, "closed", (None, None))?;
    set(&w, RUN, "open", (Some("again"), None))?;
    let side = side(&w, RUN)?;
    let keys: Vec<&str> = side
        .as_object()
        .ok_or("object")?
        .keys()
        .map(String::as_str)
        .collect();
    assert!(
        keys.contains(&"reopened") && keys.contains(&"closed"),
        "{keys:?}"
    );
    assert_eq!(side["state"], "open");
    Ok(())
}
