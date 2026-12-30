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

fn state_records(w: &World, run: &str) -> TestResult<Vec<serde_json::Value>> {
    let dir = writfold_kb::runs::dir_of(&w.kb, run);
    let mut out = Vec::new();
    for c in writfold_kb::runs::state::read_changes(&w.kb, &dir) {
        out.push(serde_json::from_str(&std::fs::read_to_string(
            w.kb.join(&c.path),
        )?)?);
    }
    Ok(out)
}

fn state_word(w: &World, run: &str) -> String {
    let dir = writfold_kb::runs::dir_of(&w.kb, run);
    let legacy = std::fs::read_to_string(w.kb.join(&dir).join("writfold-run.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["state"].as_str().map(str::to_owned));
    writfold_kb::runs::state::fold_dir(&w.kb, &dir, legacy.as_deref())
        .word()
        .to_owned()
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
    let before: Vec<_> = writfold_kb::runs::list_dirs(&w.kb)?
        .into_iter()
        .map(|(id, _)| id)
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
    let made = writfold_kb::runs::list_dirs(&w.kb)?
        .into_iter()
        .map(|(id, _)| id)
        .find(|n| !before.contains(n))
        .ok_or("no run")?;
    Ok(made)
}

#[test]
fn a_reopen_needs_its_note_and_keeps_the_close() -> TestResult {
    let w = world(&[])?;
    let (closed, exit) = set(&w, RUN, "closed", (Some("done for now"), None))?;
    assert_eq!(exit, 0, "{closed}");
    let before = state_records(&w, RUN)?;
    let (refused, exit) = set(&w, RUN, "open", (None, None))?;
    assert_eq!(exit, 3, "{refused}");
    assert!(refused.contains("is closed (2026-11-11T"), "{refused}");
    assert!(refused.contains("done for now"), "{refused}");
    assert!(refused.contains("--note TEXT [--by WHO]"), "{refused}");
    assert_eq!(state_records(&w, RUN)?, before, "nothing written");

    let (opened, exit) = set(
        &w,
        RUN,
        "open",
        (Some("review found a missed case"), Some("owner")),
    )?;
    assert_eq!(exit, 0, "{opened}");
    assert_eq!(state_word(&w, RUN), "open");
    let recs = state_records(&w, RUN)?;
    assert_eq!(recs.len(), 2, "close kept beside reopen: {recs:?}");
    assert!(
        recs.iter()
            .any(|r| r["to"] == "closed" && r["note"] == "done for now"),
        "{recs:?}"
    );
    assert!(
        recs.iter().any(|r| r["to"] == "open"
            && r["note"] == "review found a missed case"
            && r["by"] == "owner"),
        "{recs:?}"
    );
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

    // A later close writes a new close file and leaves the reopen file untouched.
    let (again, exit) = set(&w, RUN, "closed", (Some("really done"), None))?;
    assert_eq!(exit, 0, "{again}");
    assert_eq!(state_word(&w, RUN), "closed");
    let recs = state_records(&w, RUN)?;
    assert_eq!(recs.len(), 3, "{recs:?}");
    assert!(
        recs.iter()
            .any(|r| r["to"] == "closed" && r["note"] == "really done")
    );
    assert!(recs.iter().any(|r| r["to"] == "open"
        && r["note"] == "review found a missed case"
        && r["by"] == "owner"));
    Ok(())
}

#[test]
fn a_state_the_run_has_is_not_written() -> TestResult {
    let w = world(&[])?;
    let (already, exit) = set(&w, RUN, "open", (None, None))?;
    assert_eq!(exit, 0, "{already}");
    assert!(already.contains("already open"), "{already}");
    assert!(state_records(&w, RUN)?.is_empty(), "nothing written");
    set(&w, RUN, "closed", (Some("first"), None))?;
    let before = state_records(&w, RUN)?;
    let (second, exit) = set(&w, RUN, "closed", (Some("second"), None))?;
    assert_eq!(exit, 0, "{second}");
    assert!(second.contains("already closed"), "{second}");
    assert_eq!(state_records(&w, RUN)?, before, "no new state file written");
    Ok(())
}

#[test]
fn a_key_held_by_an_open_run_refuses_the_reopen() -> TestResult {
    let w = world(&[])?;
    let first = keyed(&w)?;
    assert_eq!(set(&w, &first, "closed", (None, None))?.1, 0);
    let second = keyed(&w)?;
    assert_ne!(first, second);
    let before = state_records(&w, &first)?;
    let (refused, exit) = set(&w, &first, "open", (Some("again"), None))?;
    assert_eq!(exit, 3, "{refused}");
    assert!(
        refused.contains(&second) && refused.contains(KEY),
        "{refused}"
    );
    assert_eq!(state_records(&w, &first)?, before);
    // Once the holder is closed the key is free.
    assert_eq!(set(&w, &second, "closed", (None, None))?.1, 0);
    let (opened, exit) = set(&w, &first, "open", (Some("again"), None))?;
    assert_eq!(exit, 0, "{opened}");
    assert_eq!(state_word(&w, &first), "open");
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
    assert_eq!(state_word(&w, RUN), "open");
    let recs = state_records(&w, RUN)?;
    assert!(
        recs.iter()
            .any(|r| r["to"] == "closed" && r["complete"] == "incomplete")
    );
    Ok(())
}

#[test]
fn an_older_binary_reads_the_state_past_the_new_keys() -> TestResult {
    // Write-once state files preserve both the close and the reopen records.
    let w = world(&[])?;
    set(&w, RUN, "closed", (None, None))?;
    set(&w, RUN, "open", (Some("again"), None))?;
    let recs = state_records(&w, RUN)?;
    assert!(recs.iter().any(|r| r["to"] == "closed"), "{recs:?}");
    assert!(recs.iter().any(|r| r["to"] == "open"), "{recs:?}");
    assert_eq!(state_word(&w, RUN), "open");
    Ok(())
}
