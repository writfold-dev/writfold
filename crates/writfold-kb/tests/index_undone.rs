//! A file that holds other bytes only while the index reads it (#1278):
//! changed after one observation of the KB and put back before the next
//! (an edit undone, a `git checkout` of another branch and back). Both
//! observations agree, and the bytes of the middle must not be stored
//! under that pin. The file's metadata, taken before it is read and
//! again after the second observation, shows that it was written, and it
//! is read again.
//!
//! The tests write at the seams of `index::open_probed` (`begun` and
//! `made` around a build's reads, `opened` and `read` around a
//! refresh's), of `index_verify_with` and of `index_check_with`.
mod support;

use std::cell::{Cell, RefCell};
use support::index::{built, verify};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::index::{self, IndexState, Opened};
use writfold_kb::verbs::find::Filter;
use writfold_kb::workspace::{GitTool, discover};

const FILE: &str = "harbor/STATUS.md";
const MIDDLE: &str = "# Status\n\nThe word is middleword, for a moment.\n";

fn open(w: &World, force: bool, probe: &dyn Fn(&str)) -> TestResult<Opened> {
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    Ok(index::open_probed(&ws, Some(&git), force, probe)?)
}

fn find(w: &World, word: &str) -> TestResult<String> {
    let (text, _) = w.run(&w.request(Verb::Find {
        text: word.to_owned(),
        filter: Filter::default(),
        signatures: false,
    }))?;
    Ok(text)
}

/// Writes the middle at the first `at.0` and the bytes `back` at the
/// first `at.1`; what failed, and how often each seam was passed.
struct Undo<'a> {
    w: &'a World,
    at: (&'a str, &'a str),
    back: Vec<u8>,
    passed: (Cell<usize>, Cell<usize>),
    failed: RefCell<Vec<String>>,
}

impl<'a> Undo<'a> {
    fn new(w: &'a World, at: (&'a str, &'a str)) -> TestResult<Self> {
        Ok(Self {
            w,
            at,
            back: std::fs::read(w.kb.join(FILE))?,
            passed: (Cell::new(0), Cell::new(0)),
            failed: RefCell::new(Vec::new()),
        })
    }

    fn step(&self, step: &str) {
        let (seam, bytes) = if step == self.at.0 {
            (&self.passed.0, MIDDLE.as_bytes())
        } else if step == self.at.1 {
            (&self.passed.1, self.back.as_slice())
        } else {
            return;
        };
        seam.set(seam.get() + 1);
        if seam.get() == 1
            && let Err(error) = std::fs::write(self.w.kb.join(FILE), bytes)
        {
            self.failed.borrow_mut().push(error.to_string());
        }
    }

    /// The index in place has the file as it is, and says it is current.
    fn sound(&self, word: Option<&str>) -> TestResult {
        assert_eq!(*self.failed.borrow(), Vec::<String>::new());
        let text = find(self.w, "middleword")?;
        assert!(!text.contains(FILE), "the bytes of the middle: {text}");
        assert!(text.contains("index=fresh"), "{text}");
        if let Some(word) = word {
            assert!(find(self.w, word)?.contains(FILE), "the file as it is");
        }
        let (text, exit) = verify(self.w)?;
        assert_eq!(exit, 0, "{text}");
        Ok(())
    }
}

#[test]
fn a_file_changed_and_put_back_during_a_build_is_read_again() -> TestResult {
    for force in [false, true] {
        let w = match force {
            true => built()?.0,
            false => world(&[])?,
        };
        let undo = Undo::new(&w, ("begun", "made"))?;
        let opened = open(&w, force, &|step| undo.step(step))?;
        assert_eq!(opened.state, IndexState::Rebuilt);
        assert_eq!(undo.passed.0.get(), 1, "one build");
        drop(opened);
        undo.sound(None)?;
    }
    Ok(())
}

/// The file is dirty, so the refresh reads it; it holds the middle while
/// it is read and its bytes again when the KB is observed after that.
/// Nothing is derived from that read: the refresh reads again, in the
/// same opening.
#[test]
fn a_file_changed_and_put_back_during_a_refresh_is_read_again() -> TestResult {
    let (w, _file, _place) = built()?;
    std::fs::write(w.kb.join(FILE), "# Status\n\nThe word is laterword.\n")?;
    let undo = Undo::new(&w, ("opened", "read"))?;
    let opened = open(&w, false, &|step| undo.step(step))?;
    assert_eq!(opened.state, IndexState::Refreshed(1));
    assert_eq!(undo.passed.0.get(), 1, "one opening");
    assert_eq!(undo.passed.1.get(), 2, "the read was done again");
    drop(opened);
    undo.sound(Some("laterword"))
}

/// While `index verify` builds what it compares with: the build differs
/// from the index, which is right. The verify says the KB moved, and
/// does not put the build in place.
#[test]
fn a_file_changed_and_put_back_during_a_verify_repairs_nothing() -> TestResult {
    let (w, file, _place) = built()?;
    let undo = Undo::new(&w, ("meanwhile", "after"))?;
    let output = writfold_kb::index_verify_with(
        &w.request(Verb::IndexVerify),
        &|| undo.step("meanwhile"),
        &|| undo.step("after"),
    )?;
    assert!(output.text.contains("moved"), "{}", output.text);
    assert_eq!(w.index()?, file, "the index was replaced");
    undo.sound(None)
}

/// `kb index check` derives the files again and compares: a file written
/// while it does so makes the comparison void (`moved`), where it would
/// have been a difference that the index does not have. The check has
/// one seam, before it reads, so the file is written and written back
/// there: its bytes are as before, and only its metadata tells.
#[test]
fn a_file_written_during_an_index_check_makes_it_void() -> TestResult {
    let (w, file, _place) = built()?;
    let path = w.kb.join(FILE);
    let was = std::fs::read(&path)?;
    let failed = RefCell::new(Vec::new());
    let output = writfold_kb::index_check_with(&w.request(Verb::IndexCheck), &|| {
        let done = std::fs::write(&path, MIDDLE).and_then(|()| std::fs::write(&path, &was));
        if let Err(error) = done {
            failed.borrow_mut().push(error.to_string());
        }
    })?;
    assert_eq!(failed.into_inner(), Vec::<String>::new());
    assert!(output.text.contains("moved"), "{}", output.text);
    assert!(!output.text.contains("[differs]"), "{}", output.text);
    assert_eq!(w.index()?, file);
    // At rest the same check compares, and finds the index equal.
    let (text, exit) = w.run(&w.request(Verb::IndexCheck))?;
    assert_eq!(exit, 0, "{text}");
    assert!(!text.contains("moved"), "{text}");
    Ok(())
}
