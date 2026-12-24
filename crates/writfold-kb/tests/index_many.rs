//! A change of more references than a hook of the guard derives (#1272).
//!
//! What a file costs to derive is its reference rows, and they are
//! written under the write lock. A hook that began a file of 70,000 ran
//! out of its time, dropped the work and had kept commands and rebuilds
//! from the lock meanwhile; the next hook did the same. A hook now
//! counts the references of the changed files before it takes the lock.
//! Up to 20,000 it derives. Past that it writes nothing and says at once
//! that the index is behind by more than a hook derives; a command
//! derives the change as before.
mod support;

use rusqlite::Connection;
use std::cell::RefCell;
use std::fmt::Write;
use std::time::Duration;
use support::index::{built, verify};
use support::{TestResult, World};
use writfold_kb::error::{KbError, KeptBehind};
use writfold_kb::index::wait::Whole;
use writfold_kb::index::{self, IndexState, Opened};
use writfold_kb::layout::classify;
use writfold_kb::workspace::{GitTool, discover};

const FILE: &str = "harbor/MANY.md";
const OTHER: &str = "harbor/MANY-TOO.md";
const LONG: Duration = Duration::from_secs(60);
/// What a hook derives at most (`index::refresh::files::REFERENCES`).
const BOUND: usize = 20_000;

/// A file of exactly `references` references: words that read as commits.
fn text(references: usize, from: usize) -> TestResult<String> {
    let mut text = String::from("# Many\n\n");
    for n in 0..references {
        let end = if n % 8 == 7 { '\n' } else { ' ' };
        write!(text, "c{:07x}{end}", 0x010_0000 + from + n)?;
    }
    text.push('\n');
    let kind = classify(FILE).ok_or("an input")?;
    let facts = writfold_kb::parse::parse(FILE, kind, text.as_bytes())?;
    assert_eq!(facts.references.len(), references, "the test's file");
    Ok(text)
}

fn open(w: &World, hook: bool, probe: &dyn Fn(&str)) -> Result<Opened, KbError> {
    let mut ws = discover(Some(&w.kb), &w.base)?;
    ws.hook = hook;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    index::open_probed(&ws, Some(&git), false, probe)
}

fn pin(file: &std::path::Path) -> TestResult<String> {
    let conn = Connection::open(file)?;
    Ok(conn.query_row("SELECT value FROM meta WHERE key = 'pin'", [], |r| r.get(0))?)
}

#[test]
fn a_hook_derives_a_change_of_as_many_references_as_the_bound() -> TestResult {
    let (w, _file, _place) = built()?;
    std::fs::write(w.kb.join(FILE), text(BOUND - 1, 0)?)?;
    std::fs::write(w.kb.join(OTHER), text(1, BOUND)?)?;
    let hook = Whole::begin(Some(LONG));
    let opened = open(&w, true, &|_| {})?;
    assert_eq!(opened.state, IndexState::Refreshed(2));
    drop(opened);
    drop(hook);
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

/// One reference more, in two files: the hook writes nothing, never has
/// the write lock, and answers at once. A command derives the change.
#[test]
fn a_hook_does_not_derive_a_change_of_more_references() -> TestResult {
    let (w, file, _place) = built()?;
    let before = pin(&file)?;
    std::fs::write(w.kb.join(FILE), text(BOUND, 0)?)?;
    std::fs::write(w.kb.join(OTHER), text(1, BOUND)?)?;
    let passed = RefCell::new(Vec::new());
    let failed = RefCell::new(Vec::new());
    let began = std::time::Instant::now();
    let hook = Whole::begin(Some(LONG));
    let ended = open(&w, true, &|step| {
        passed.borrow_mut().push(step.to_owned());
        // Whenever the hook is at a seam, the write lock is free.
        let free = Connection::open(&file).and_then(|other| {
            other.busy_timeout(Duration::ZERO)?;
            other.execute_batch("BEGIN IMMEDIATE; ROLLBACK")
        });
        if let Err(error) = free {
            failed.borrow_mut().push(format!("{step}: {error}"));
        }
    });
    drop(hook);
    match ended {
        Err(KbError::FarBehind { changed, kept }) => {
            assert_eq!((changed, kept), (2, KeptBehind::Many));
        }
        Err(other) => return Err(other.to_string().into()),
        Ok(opened) => return Err(format!("{:?}", opened.state).into()),
    }
    assert_eq!(*failed.borrow(), Vec::<String>::new());
    // One look: it did not go round, and read no file to derive it.
    assert_eq!(*passed.borrow(), ["opened"], "the seams it passed");
    assert!(began.elapsed() < Duration::from_secs(20), "it waited");
    assert_eq!(pin(&file)?, before, "something was stored");
    let said = KbError::FarBehind {
        changed: 2,
        kept: KeptBehind::Many,
    }
    .to_string();
    assert_eq!(
        said,
        "index: 2 files behind the KB, with more references in the changed files than a hook derives: `writfold kb brief` brings it up to date"
    );
    // A command has no such bound, and neither has a hook that is not
    // one of the guard.
    let opened = open(&w, false, &|_| {})?;
    assert_eq!(opened.state, IndexState::Refreshed(2));
    drop(opened);
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

/// The hook brought the index up to the KB itself, earlier in the same
/// call, and the KB then got a change of more references than it
/// derives: it decides from the index as it is, which is the KB as the
/// hook observed it after the call began.
#[test]
fn a_hook_takes_the_index_it_observed_itself_before_such_a_change() -> TestResult {
    let (w, file, _place) = built()?;
    std::fs::write(w.kb.join(OTHER), text(1, BOUND)?)?;
    let hook = Whole::begin(Some(LONG));
    let first = open(&w, true, &|_| {})?;
    assert_eq!(first.state, IndexState::Refreshed(1));
    let at = first.pin.digest.clone();
    drop(first);
    std::fs::write(w.kb.join(FILE), text(BOUND + 1, 0)?)?;
    let second = open(&w, true, &|_| {})?;
    assert_eq!(second.state, IndexState::Fresh);
    assert_eq!(second.pin.digest, at);
    drop(second);
    drop(hook);
    assert_eq!(pin(&file)?, at);
    Ok(())
}

/// A file of more references than the bound that the index has as it
/// is, among the paths a refresh reads because it is not committed: it
/// is not derived, so it does not count, and the hook derives the small
/// change beside it.
#[test]
fn a_file_the_index_has_as_it_is_does_not_count() -> TestResult {
    let (w, _file, _place) = built()?;
    std::fs::write(w.kb.join(FILE), text(BOUND + 1, 0)?)?;
    let command = open(&w, false, &|_| {})?;
    assert_eq!(command.state, IndexState::Refreshed(1));
    drop(command);
    std::fs::write(w.kb.join(OTHER), text(1, BOUND + 1)?)?;
    let hook = Whole::begin(Some(LONG));
    let opened = open(&w, true, &|_| {})?;
    assert!(
        matches!(opened.state, IndexState::Refreshed(_)),
        "{:?}",
        opened.state
    );
    drop(opened);
    drop(hook);
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}
