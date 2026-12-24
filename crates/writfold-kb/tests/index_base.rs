//! A refresh that waited for the write lock while another process stored
//! another pin (#1332).
//!
//! A refresh reads only the files that differ between the pin the index
//! is at and the KB as observed. It read that pin before it took the
//! write lock. When another process stored a different pin while this one
//! waited, the set was computed against a pin the index had left: a file
//! that the other derived and that was put back to its committed bytes
//! since is in neither set, was not read, and its rows of the other pin
//! were stored under the new one. The index then named a state of the KB
//! that it was not the derivation of.
//!
//! The test stands at the seam `stored` of `index::open_probed`: the
//! refresh has read the stored pin and has not taken the write lock.
mod support;

use std::cell::RefCell;
use support::index::{built, verify};
use support::{TestResult, World};
use writfold_kb::Verb;
use writfold_kb::index::{self, IndexState, Opened};
use writfold_kb::verbs::find::Filter;
use writfold_kb::workspace::{GitTool, discover};

const RECORD: &str = "harbor/STATUS.md";
const WORD: &str = "putbackword";

fn open(w: &World, probe: &dyn Fn(&str)) -> TestResult<Opened> {
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    Ok(index::open_probed(&ws, Some(&git), false, probe)?)
}

fn find(w: &World, word: &str) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::Find {
        text: word.to_owned(),
        filter: Filter::default(),
        signatures: false,
    }))
}

/// What another process does while this one waits for the write lock: a
/// record is edited, the index is refreshed to that, and the record is
/// put back as it is committed.
fn another_process(w: &World) -> TestResult {
    let committed = std::fs::read(w.kb.join(RECORD))?;
    let mut edited = committed.clone();
    edited.extend_from_slice(format!("\nThe word is {WORD}.\n").as_bytes());
    std::fs::write(w.kb.join(RECORD), edited)?;
    let other = open(w, &|_| {})?;
    assert_eq!(other.state, IndexState::Refreshed(2));
    drop(other);
    let (text, exit) = find(w, WORD)?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains(RECORD), "the other process's index: {text}");
    std::fs::write(w.kb.join(RECORD), committed)?;
    Ok(())
}

#[test]
fn a_refresh_reads_what_differs_from_the_pin_the_index_is_at_under_the_lock() -> TestResult {
    let (w, _file, _place) = built()?;
    // This process's observation: one new file, the record as committed.
    std::fs::write(
        w.kb.join("harbor/base-other.md"),
        "# Other\n\nThe word is otherword.\n",
    )?;
    let passed = std::cell::Cell::new(0_usize);
    let failed = RefCell::new(Vec::new());
    let opened = open(&w, &|step| {
        if step == "stored" {
            passed.set(passed.get() + 1);
            if passed.get() == 1
                && let Err(error) = another_process(&w)
            {
                failed.borrow_mut().push(error.to_string());
            }
        }
    })?;
    assert_eq!(*failed.borrow(), Vec::<String>::new());
    assert_eq!(passed.get(), 1, "the seam before the write lock");
    // The record was derived again: the index had the other pin's rows.
    assert_eq!(opened.state, IndexState::Refreshed(1));
    drop(opened);
    // The index is at the KB as it is, where no file has the word.
    let (text, exit) = find(&w, WORD)?;
    println!("find: exit {exit}: {text}");
    assert!(text.contains("index=fresh"), "{text}");
    assert!(!text.contains(RECORD), "a row of another pin: {text}");
    let (text, exit) = verify(&w)?;
    println!("verify: exit {exit}: {text}");
    assert_eq!(exit, 0, "{text}");
    let (text, _) = find(&w, "otherword")?;
    assert!(text.contains("harbor/base-other.md"), "{text}");
    Ok(())
}
