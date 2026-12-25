//! A refresh reads the changed files first and derives after (#1272).
//!
//! A refresh that derived while it read stored only if the KB held still
//! for as long as it derived. With files that take a second to derive
//! being rewritten every second, none ended: each threw its work away,
//! and the next began from nothing. Now only the read has to meet no
//! edit. The bytes that were read are derived and stored under the pin
//! that was observed, whatever the KB does meanwhile: the index is the
//! derivation of the KB as it was then, and names that state.
//!
//! The tests stand at the seams of `index::open_probed`: `file` before a
//! changed file is read, `read` when all are read and the KB is not yet
//! observed again, `derive` before a file is derived from what was read.
mod support;

use rusqlite::Connection;
use std::cell::{Cell, RefCell};
use support::index::{built, verify};
use support::{TestResult, World};
use writfold_kb::Verb;
use writfold_kb::index::{self, IndexState, Opened};
use writfold_kb::verbs::find::Filter;
use writfold_kb::workspace::{GitTool, discover};

const ONE: &str = "harbor/READ-ONE.md";
const TWO: &str = "harbor/READ-TWO.md";

fn text(word: &str) -> String {
    format!("# Read\n\nThe word is {word}.\n")
}

fn open(w: &World, probe: &dyn Fn(&str)) -> TestResult<Opened> {
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    Ok(index::open_probed(&ws, Some(&git), false, probe)?)
}

/// The digest of the KB's pin as it is observed now.
fn observed(w: &World) -> TestResult<String> {
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let repo = ws.repo.as_ref().ok_or("the KB is under Git")?;
    Ok(index::observe(&ws, repo, &git)?.pin.digest)
}

fn find(w: &World, word: &str) -> TestResult<String> {
    let (text, _) = w.run(&w.request(Verb::Find {
        text: word.to_owned(),
        filter: Filter::default(),
        signatures: false,
    }))?;
    Ok(text)
}

/// The size the index has for `path`.
fn size(conn: &Connection, path: &str) -> TestResult<usize> {
    Ok(
        conn.query_row("SELECT size FROM files WHERE path = ?1", [path], |r| {
            r.get(0)
        })?,
    )
}

/// Seams passed, by name, and what went wrong in a seam.
#[derive(Default)]
struct Seams {
    passed: RefCell<Vec<String>>,
    failed: RefCell<Vec<String>>,
}

impl Seams {
    /// Count `step`; how often it has been passed.
    fn pass(&self, step: &str) -> usize {
        self.passed.borrow_mut().push(step.to_owned());
        self.count(step)
    }

    fn count(&self, step: &str) -> usize {
        self.passed.borrow().iter().filter(|s| *s == step).count()
    }

    fn write(&self, w: &World, path: &str, text: &str) {
        if let Err(error) = std::fs::write(w.kb.join(path), text) {
            self.failed.borrow_mut().push(error.to_string());
        }
    }

    fn sound(&self) -> TestResult {
        match self.failed.borrow().as_slice() {
            [] => Ok(()),
            failed => Err(format!("a write in a seam failed: {failed:?}").into()),
        }
    }
}

/// The KB is edited while the refresh derives what it read. The refresh
/// stores what it read, under the pin it observed: the index is the KB as
/// it was, and the next command finds it one file behind.
#[test]
fn an_edit_while_a_refresh_derives_costs_it_nothing() -> TestResult {
    let (w, _file, _place) = built()?;
    std::fs::write(w.kb.join(ONE), text("firstword"))?;
    std::fs::write(w.kb.join(TWO), text("secondword"))?;
    let read_at = observed(&w)?;
    let later = text("a much later word, laterword");
    let seams = Seams::default();
    let opened = open(&w, &|step| {
        if seams.pass(step) == 1 && step == "derive" {
            seams.write(&w, TWO, &later);
        }
    })?;
    seams.sound()?;
    assert_eq!(opened.state, IndexState::Refreshed(2));
    assert_eq!((seams.count("read"), seams.count("derive")), (1, 2));
    // The pin and the rows are of the KB as it was read.
    assert_eq!(opened.pin.digest, read_at);
    assert_ne!(observed(&w)?, read_at, "the KB has moved on");
    assert_eq!(size(&opened.conn, TWO)?, text("secondword").len());
    drop(opened);
    // The next command reads the one file that changed since.
    let found = find(&w, "laterword")?;
    assert!(found.contains(TWO), "{found}");
    assert!(found.contains("index=refreshed:1"), "{found}");
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

/// An edit during the read: nothing is derived from that read. The
/// refresh reads again and stores the KB as it is then.
#[test]
fn a_read_that_met_an_edit_is_done_again_and_nothing_of_it_is_derived() -> TestResult {
    let (w, _file, _place) = built()?;
    std::fs::write(w.kb.join(ONE), text("firstword"))?;
    let seams = Seams::default();
    let opened = open(&w, &|step| {
        if seams.pass(step) == 1 && step == "read" {
            seams.write(&w, TWO, &text("secondword"));
        }
    })?;
    seams.sound()?;
    assert_eq!(opened.state, IndexState::Refreshed(2));
    assert_eq!((seams.count("read"), seams.count("derive")), (2, 2));
    // Derived once, after the second read: no `derive` before it.
    let passed = seams.passed.borrow();
    let last_read = passed.iter().rposition(|s| s == "read");
    let first_derive = passed.iter().position(|s| s == "derive");
    assert!(last_read < first_derive, "{passed:?}");
    assert_eq!(opened.pin.digest, observed(&w)?, "the KB as it is");
    drop(opened);
    let found = find(&w, "secondword")?;
    assert!(
        found.contains(TWO) && found.contains("index=fresh"),
        "{found}"
    );
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

/// A file is written while the first read reads it, and put back before
/// that read ends; another file changes. The second read reads both: one
/// that read only what differs between the two observations would keep
/// the bytes of the middle for the first.
#[test]
fn every_file_of_an_earlier_read_is_read_again_in_the_last() -> TestResult {
    let (w, _file, _place) = built()?;
    std::fs::write(w.kb.join(ONE), text("firstword"))?;
    std::fs::write(w.kb.join(TWO), text("secondword"))?;
    let seams = Seams::default();
    let files = Cell::new(0_usize);
    let opened = open(&w, &|step| match (step, seams.pass(step)) {
        // Before the first file is read, and before the second.
        ("file", 1) => seams.write(&w, ONE, &text("middleword, for a while")),
        ("file", 2) => seams.write(&w, ONE, &text("firstword")),
        ("read", 1) => seams.write(&w, TWO, &text("changedword")),
        ("file", _) => files.set(files.get() + 1),
        _ => {}
    })?;
    seams.sound()?;
    assert_eq!(seams.count("read"), 2);
    assert_eq!(files.get(), 2, "the second read reads both files");
    assert_eq!(opened.state, IndexState::Refreshed(2));
    assert_eq!(opened.pin.digest, observed(&w)?);
    assert_eq!(size(&opened.conn, ONE)?, text("firstword").len());
    drop(opened);
    let found = find(&w, "middleword")?;
    assert!(!found.contains(ONE), "the bytes of the middle: {found}");
    assert!(found.contains("index=fresh"), "{found}");
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}
