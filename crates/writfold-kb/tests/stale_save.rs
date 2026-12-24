//! `kb stale` saves its verdicts in one transaction (#1220), and saving is
//! never what makes it fail: its answer is the same when it cannot.
mod support;

use rusqlite::Connection;
use std::path::PathBuf;
use support::{NOW, TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::session::Session;
use writfold_kb::workspace::{GitTool, discover};

const CITES: usize = 60;
const STALE: Verb = Verb::Stale {
    scope: None,
    offline: false,
    cached: false,
};

/// A KB with [`CITES`] more citations, indexed, and its index file.
fn cited() -> TestResult<(World, PathBuf)> {
    let w = world(&[])?;
    let tokens: String = (0..CITES)
        .map(|n| {
            format!("⟦cite kind=web url=https://example.invalid/{n} seen=2026-11-10T00:00Z⟧\n\n")
        })
        .collect();
    std::fs::write(
        w.kb.join("lantern/many.md"),
        format!("# Many sources\n\n{tokens}"),
    )?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "-m", "many"])?;
    w.run(&w.request(Verb::IndexStatus))?;
    let file = w.index()?;
    Ok((w, file))
}

/// SQLite's file change counter: one more for each committed write.
fn commits(file: &PathBuf) -> TestResult<u32> {
    let bytes = std::fs::read(file)?;
    let counter = bytes.get(24..28).ok_or("no header")?;
    Ok(u32::from_be_bytes(counter.try_into()?))
}

fn saved(file: &PathBuf) -> TestResult<usize> {
    let conn = Connection::open(file)?;
    Ok(conn.query_row("SELECT count(*) FROM cite_checks", [], |r| r.get(0))?)
}

/// The rows and the exit code: what the answer says, without the note.
fn said(text: &str) -> Vec<&str> {
    text.lines().filter(|l| !l.starts_with("# ")).collect()
}

#[test]
fn every_verdict_is_saved_by_one_commit() -> TestResult {
    let (w, file) = cited()?;
    let before = commits(&file)?;
    let (text, _) = w.run(&w.request(STALE))?;
    assert!(!text.contains("not saved"), "{text}");
    assert_eq!(commits(&file)? - before, 1, "{text}");
    assert!(saved(&file)? >= CITES, "{text}");
    Ok(())
}

#[test]
fn a_locked_index_costs_the_saving_and_not_the_answer() -> TestResult {
    let (w, file) = cited()?;
    let writer = Connection::open(&file)?;
    writer.execute_batch("BEGIN IMMEDIATE")?;
    let (locked, exit) = w.run(&w.request(STALE))?;
    writer.execute_batch("ROLLBACK")?;
    assert!(
        locked.contains("these verdicts were not saved: another process is writing the index"),
        "{locked}"
    );
    assert_eq!(saved(&file)?, 0);
    let (free, again) = w.run(&w.request(STALE))?;
    assert_eq!((said(&locked), exit), (said(&free), again));
    assert!(!free.contains("not saved"), "{free}");
    assert!(saved(&file)? >= CITES);
    Ok(())
}

/// Verdicts are kept by place. Once the index is another snapshot's, a
/// place may hold another token, so none is saved.
#[test]
fn verdicts_of_an_older_snapshot_are_not_saved() -> TestResult {
    let (w, file) = cited()?;
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let session = Session::open(&ws, Some(&tool), false, NOW)?;
    Connection::open(&file)?.execute("UPDATE meta SET value = 'another' WHERE key = 'pin'", [])?;
    let answer = writfold_kb::verbs::stale::stale(&session, None, false, false)?;
    assert!(
        answer
            .notes
            .iter()
            .any(|n| n.contains("moved to another snapshot")),
        "{:?}",
        answer.notes
    );
    assert_eq!(saved(&file)?, 0);
    Ok(())
}

/// A rebuild put a file of its own in place while this command ran
/// (#1226): SQLite refuses a write to the file that left its path, so
/// nothing is saved, and the answer says so and is not an error.
#[test]
fn a_replaced_index_costs_the_saving_and_not_the_answer() -> TestResult {
    use writfold_kb::index::place::Place;
    let (w, file) = cited()?;
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let session = Session::open(&ws, Some(&tool), false, NOW)?;
    let place = Place::beside(&file).ok_or("an index file name")?;
    let temporary = place.temporary("rebuild");
    std::fs::copy(&file, &temporary)?;
    let new = place.put(&temporary, std::time::Duration::from_millis(50))?;
    let answer = writfold_kb::verbs::stale::stale(&session, None, false, false)?;
    assert!(
        answer
            .notes
            .iter()
            .any(|n| n.contains("not saved: a rebuild replaced the index meanwhile")),
        "{:?}",
        answer.notes
    );
    assert_eq!(saved(&new)?, 0);
    assert!(!file.exists(), "nothing was written at the old name");
    Ok(())
}
