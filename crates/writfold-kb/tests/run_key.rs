//! One open run per key (#244): `checkpoint --new-run --key K` creates a
//! run, continues the one open run that carries the key, or refuses when
//! two do, as the proved `runs::keyed` decides; the check is repeated under
//! the write lock; a closed run does not count; closing and reopening keep
//! the key; `runs --key K` lists the key's runs and flags `!duplicate-key`.
mod support;

use std::path::PathBuf;
use std::sync::Mutex;
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_kb::write::status::SetStatus;
use writfold_kb::write::{Step, Write};

const KEY: &str = "proposal/2026-11-28-ledger-retry";

fn runs(w: &World) -> TestResult<Vec<String>> {
    let mut found: Vec<String> = writfold_kb::runs::list_dirs(&w.kb)?
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    found.sort();
    Ok(found)
}

fn opening(note: &str) -> Write {
    Write::Checkpoint(Checkpoint {
        artifacts: Vec::new(),
        run: None,
        new_run: Some(NewRun {
            project: "harbor".into(),
            task: "Retry ledger connections".into(),
            mode: None,
            key: Some(KEY.into()),
        }),
        note: note.into(),
    })
}

fn keyed(w: &World, note: &str) -> TestResult<(String, u8)> {
    let request = w.request(Verb::Write(opening(note)));
    // A typed refusal comes back as an error; the binary prints it with exit 3.
    Ok(match writfold_kb::run(&request) {
        Ok(output) => (output.text, output.exit),
        Err(writfold_kb::error::KbError::Refused(why)) => (why, 3),
        Err(other) => return Err(other.into()),
    })
}

/// A reopen says why: `--note`.
fn setting(run: &str, state: &str) -> Write {
    Write::SetStatus(SetStatus {
        target: run.into(),
        state: state.into(),
        by: None,
        superseded_by: None,
        note: (state == "open").then(|| "again".into()),
        commit: None,
        evidence: None,
        run: None,
        repo: None,
        incomplete: false,
    })
}

fn set(w: &World, run: &str, state: &str) -> TestResult<(String, u8)> {
    let output = writfold_kb::run(&w.request(Verb::Write(setting(run, state))))?;
    Ok((output.text, output.exit))
}

fn listed(w: &World) -> TestResult<String> {
    let verb = Verb::Runs {
        open: false,
        project: None,
        plan: false,
        key: Some(KEY.into()),
    };
    Ok(writfold_kb::run(&w.request(verb))?.text)
}

fn key_of(w: &World, run: &str) -> TestResult<Option<String>> {
    let dir = writfold_kb::runs::dir_of(&w.kb, run);
    let text = std::fs::read_to_string(w.kb.join(dir).join("writfold-run.json"))?;
    let value: serde_json::Value = serde_json::from_str(&text)?;
    Ok(value["key"].as_str().map(str::to_owned))
}

#[test]
fn the_same_call_twice_gives_one_run() -> TestResult {
    let w = world(&[])?;
    let before = runs(&w)?;
    let (first, exit) = keyed(&w, "start")?;
    assert_eq!(exit, 0, "{first}");
    let after = runs(&w)?;
    assert_eq!(after.len(), before.len() + 1);
    let run = after
        .iter()
        .find(|r| !before.contains(r))
        .cloned()
        .ok_or("new run")?;
    assert_eq!(key_of(&w, &run)?.as_deref(), Some(KEY));
    assert!(first.contains(&format!("key={KEY}")), "{first}");

    let (again, exit) = keyed(&w, "start")?;
    assert_eq!(exit, 0, "{again}");
    assert_eq!(runs(&w)?, after, "no run was created");
    assert!(again.contains("is already open for key"), "{again}");
    assert!(again.contains("already holds this note"), "{again}");

    let (more, exit) = keyed(&w, "second entry")?;
    assert_eq!(exit, 0, "{more}");
    let run_dir = writfold_kb::runs::dir_of(&w.kb, &run);
    let all_entries: String = writfold_kb::runs::checkpoint_files(&w.kb, &run_dir)
        .into_iter()
        .filter_map(|p| std::fs::read_to_string(w.kb.join(p)).ok())
        .collect();
    assert!(all_entries.contains("second entry"), "{all_entries}");

    // Closing and reopening keep the key.
    assert_eq!(set(&w, &run, "closed")?.1, 0);
    assert_eq!(key_of(&w, &run)?.as_deref(), Some(KEY));
    // A closed run with the key does not count: a new one is opened.
    let (fresh, exit) = keyed(&w, "after close")?;
    assert_eq!(exit, 0, "{fresh}");
    assert!(
        fresh.contains(&format!("run {run} carries this key and is closed")),
        "{fresh}"
    );
    assert_eq!(runs(&w)?.len(), after.len() + 1);
    Ok(())
}

#[test]
fn two_open_runs_with_one_key_are_never_chosen_between() -> TestResult {
    let w = world(&[])?;
    keyed(&w, "start")?;
    let first = runs(&w)?;
    // A second open run with the key, as a merge from another clone leaves it.
    let one = first
        .iter()
        .find(|r| key_of(&w, r).ok().flatten().is_some())
        .cloned()
        .ok_or("keyed run")?;
    let copy = format!("{one}-x");
    let src = w.kb.join(writfold_kb::runs::dir_of(&w.kb, &one));
    let dst = src.with_file_name(&copy);
    std::fs::create_dir_all(&dst)?;
    for entry in std::fs::read_dir(&src)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            let text = std::fs::read_to_string(entry.path())?.replace(&one, &copy);
            std::fs::write(dst.join(entry.file_name()), text)?;
        }
    }
    let (refused, exit) = keyed(&w, "next")?;
    assert_eq!(exit, 3, "{refused}");
    assert!(
        refused.contains(&one) && refused.contains(&copy),
        "both named: {refused}"
    );
    assert!(refused.contains("duplicate-key"), "{refused}");
    let list = listed(&w)?;
    assert!(list.contains("!duplicate-key"), "{list}");
    // Closing one leaves one: it is continued.
    assert_eq!(set(&w, &copy, "closed")?.1, 0);
    let (continued, exit) = keyed(&w, "next")?;
    assert_eq!(exit, 0, "{continued}");
    assert!(
        continued.contains(&format!("run {one} is already open for key")),
        "{continued}"
    );
    Ok(())
}

#[test]
fn two_writers_at_once_give_one_run() -> TestResult {
    let w = world(&[])?;
    let before = runs(&w)?.len();
    let call = |note: &str| keyed(&w, note).map_err(|e| e.to_string());
    let results: Vec<Result<(String, u8), String>> = std::thread::scope(|s| {
        let a = s.spawn(|| call("start a"));
        let b = s.spawn(|| call("start b"));
        vec![
            a.join().unwrap_or_else(|_| Err("thread".into())),
            b.join().unwrap_or_else(|_| Err("thread".into())),
        ]
    });
    let keyed_runs = runs(&w)?
        .into_iter()
        .filter(|r| key_of(&w, r).ok().flatten().is_some())
        .count();
    assert_eq!(keyed_runs, 1, "one run for the key; results {results:?}");
    assert_eq!(runs(&w)?.len(), before + 1);
    // The loser either continued the winner's run or met a conflict under
    // the lock; it never made a second run for the key, and never ended
    // with a bare IO error (#281).
    let ok = results.iter().filter(|r| matches!(r, Ok((_, 0)))).count();
    assert!(ok >= 1, "{results:?}");
    assert!(
        results.iter().all(|r| matches!(r, Ok((_, 0 | 3)))),
        "each call continues or is refused: {results:?}"
    );
    Ok(())
}

/// The run the probe brings back once the lock is taken: what it moves, and
/// to where. The probe is a plain function, so this is global, and
/// [`SERIAL`] keeps one probed write at a time.
static ARRIVES: Mutex<Option<(PathBuf, PathBuf)>> = Mutex::new(None);
static SERIAL: Mutex<()> = Mutex::new(());

fn arrive(step: Step) {
    if step != Step::Locked {
        return;
    }
    let due = ARRIVES.lock().ok().and_then(|mut held| held.take());
    if let Some((from, to)) = due {
        assert!(std::fs::rename(from, to).is_ok());
    }
}

/// `verb` while `run` is out of sight until the write lock is taken, as when
/// another writer publishes it between the plan and the lock: the refusal.
fn arriving(w: &World, run: &str, verb: Write) -> TestResult<String> {
    let _serial = SERIAL.lock().map_err(|e| e.to_string())?;
    let (at, away) = (
        w.kb.join(writfold_kb::runs::dir_of(&w.kb, run)),
        w.kb.join("../away"),
    );
    std::fs::rename(&at, &away)?;
    *ARRIVES.lock().map_err(|e| e.to_string())? = Some((away, at));
    let mut request = w.request(Verb::Write(verb));
    request.probe = arrive;
    match writfold_kb::run(&request) {
        Err(writfold_kb::error::KbError::Refused(why)) => Ok(why),
        Err(other) => Err(other.into()),
        Ok(output) => Err(format!("not refused: {}", output.text).into()),
    }
}

/// The check `--new-run --key` made while planning is made again under the
/// write lock: a run that arrived in between is not doubled.
#[test]
fn a_run_that_arrives_before_the_lock_is_not_doubled() -> TestResult {
    let w = world(&[])?;
    keyed(&w, "start")?;
    let there = runs(&w)?
        .into_iter()
        .find(|r| key_of(&w, r).ok().flatten().is_some())
        .ok_or("keyed run")?;
    let count = runs(&w)?.len();
    let why = arriving(&w, &there, opening("second"))?;
    assert!(why.contains("is already open for key"), "{why}");
    assert_eq!(runs(&w)?.len(), count);
    Ok(())
}

/// So is the one a reopen made.
#[test]
fn a_reopen_is_refused_when_a_run_with_the_key_arrives_before_the_lock() -> TestResult {
    let w = world(&[])?;
    let keyed_runs = |w: &World| -> TestResult<Vec<String>> {
        Ok(runs(w)?
            .into_iter()
            .filter(|r| key_of(w, r).ok().flatten().is_some())
            .collect())
    };
    keyed(&w, "start")?;
    let first = keyed_runs(&w)?.pop().ok_or("keyed run")?;
    set(&w, &first, "closed")?;
    keyed(&w, "after close")?;
    let second = (keyed_runs(&w)?.into_iter())
        .find(|r| *r != first)
        .ok_or("second run")?;
    let why = arriving(&w, &second, setting(&first, "open"))?;
    assert!(why.contains("is already open for key"), "{why}");
    let sidecar =
        w.kb.join(writfold_kb::runs::dir_of(&w.kb, &first))
            .join("writfold-run.json");
    let after = std::fs::read_to_string(sidecar)?;
    let state: Vec<&str> = after.lines().filter(|l| l.contains("\"state\"")).collect();
    assert!(state.iter().any(|l| l.contains("closed")), "{after}");
    Ok(())
}
