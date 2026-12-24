//! A change of more bytes than a refresh holds (#1272).
//!
//! A refresh holds the changed files in memory before it derives them, up
//! to 64 MiB. A larger change is derived as it is read, in one round, and
//! stored only if the KB held still meanwhile, as every refresh was
//! before. Every test of this file sets the bound to nothing, so each
//! refresh of this process is such a one.
mod support;

use std::cell::RefCell;
use support::index::{built, verify};
use support::{TestResult, World};
use writfold_kb::index::{self, IndexState, Opened};
use writfold_kb::workspace::{GitTool, discover};

const ONE: &str = "harbor/STREAM-ONE.md";
const TWO: &str = "harbor/STREAM-TWO.md";

fn open(w: &World, probe: &dyn Fn(&str)) -> TestResult<Opened> {
    index::hold_at_most(0);
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    Ok(index::open_probed(&ws, Some(&git), false, probe)?)
}

fn count(passed: &RefCell<Vec<String>>, step: &str) -> usize {
    passed.borrow().iter().filter(|s| *s == step).count()
}

#[test]
fn a_change_too_large_to_hold_is_derived_as_it_is_read() -> TestResult {
    let (w, _file, _place) = built()?;
    std::fs::write(w.kb.join(ONE), "# Stream\n\nThe word is streamword.\n")?;
    std::fs::write(w.kb.join(TWO), "# Stream\n\nThe word is otherword.\n")?;
    let passed = RefCell::new(Vec::new());
    let opened = open(&w, &|step| passed.borrow_mut().push(step.to_owned()))?;
    assert_eq!(opened.state, IndexState::Refreshed(2));
    // Nothing was held: no file is derived after the read.
    assert_eq!((count(&passed, "read"), count(&passed, "derive")), (1, 0));
    drop(opened);
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

/// The KB changes while such a refresh derives: nothing is stored, and it
/// does not read again in the same transaction. Three refreshes that each
/// met an edit, and the answer is from the index as it is.
#[test]
fn a_change_too_large_to_hold_is_stored_only_if_the_kb_held_still() -> TestResult {
    let (w, file, _place) = built()?;
    let pin = |file: &std::path::Path| -> TestResult<String> {
        let conn = rusqlite::Connection::open(file)?;
        Ok(conn.query_row("SELECT value FROM meta WHERE key = 'pin'", [], |r| r.get(0))?)
    };
    let before = pin(&file)?;
    std::fs::write(w.kb.join(ONE), "# Stream\n\nThe word is streamword.\n")?;
    let passed = RefCell::new(Vec::new());
    let failed = RefCell::new(Vec::new());
    let opened = open(&w, &|step| {
        passed.borrow_mut().push(step.to_owned());
        let reads = count(&passed, "read");
        if step == "read" && reads <= 10 {
            let text = format!("# Stream\n\nThe word is movingword{reads}.\n");
            if let Err(error) = std::fs::write(w.kb.join(TWO), text) {
                failed.borrow_mut().push(error.to_string());
            }
        }
    })?;
    assert_eq!(*failed.borrow(), Vec::<String>::new());
    assert_eq!(opened.state, IndexState::Behind(2));
    assert_eq!((count(&passed, "opened"), count(&passed, "read")), (3, 3));
    drop(opened);
    assert_eq!(pin(&file)?, before, "something was stored");
    // At rest, the same refresh stores.
    let opened = open(&w, &|_| {})?;
    assert_eq!(opened.state, IndexState::Refreshed(2));
    drop(opened);
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}
