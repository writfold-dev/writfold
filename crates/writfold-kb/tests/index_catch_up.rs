//! The KB is edited while its index is built or refreshed (#1238).
//!
//! A build takes a minute on a large KB, and with agents at work the KB
//! does not hold still that long. A finished build is not thrown away: in
//! its own file it is refreshed to the KB as it is now, and put in place
//! at that pin. A refresh of the index in place that loses to edits in
//! every round answers from the index as it is and says `index=behind`.
//! Refused is a build during whose five refreshes the KB changed each
//! time, and then after one build, not three.
//!
//! A refresh reads the changed files first and derives after (#1272). An
//! edit before or during that read makes it read again, in the same
//! transaction; a refresh loses only when each of its six reads met an
//! edit.
//!
//! The tests edit the KB at the seams of `index::open_probed`: `made`
//! (the build is whole in its own file), `moved` (the KB was observed
//! changed, and the refresh of the build has not begun), `opened` (the
//! index in place is open and its refresh has not begun) and `read` (a
//! refresh has read the changed files and not yet observed the KB again).
mod support;

use rusqlite::{Connection, OptionalExtension};
use std::cell::{Cell, RefCell};
use support::index::{built, index_files, leftovers, verify};
use support::{TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::index::{self, IndexState, Opened};
use writfold_kb::verbs::find::Filter;
use writfold_kb::workspace::{GitTool, discover};

/// Edits of the KB made from a seam, counted.
#[derive(Default)]
struct Edits {
    made: Cell<usize>,
    failed: RefCell<Vec<String>>,
}

impl Edits {
    fn path(n: usize) -> String {
        format!("harbor/caught-{n}.md")
    }

    fn word(n: usize) -> String {
        format!("caughtword{n}")
    }

    /// A new file, a changed file and, the first time, a removed one;
    /// with `commit`, as a commit.
    fn edit(&self, w: &World, commit: bool) {
        let n = self.made.get() + 1;
        self.made.set(n);
        let done = (|| -> TestResult {
            let text = format!("# Caught {n}\n\nThe word is {}.\n", Self::word(n));
            std::fs::write(w.kb.join(Self::path(n)), text)?;
            let status = w.kb.join("harbor/STATUS.md");
            let mut text = std::fs::read_to_string(&status)?;
            text.push_str(&format!("\nEdit {n} was made while the index was built.\n"));
            std::fs::write(&status, text)?;
            if n == 1 {
                std::fs::remove_file(w.kb.join("lantern/README.md"))?;
            }
            if commit {
                git(&w.kb, &["add", "-A"])?;
                git(&w.kb, &["commit", "-q", "-m", "an edit during a build"])?;
            }
            Ok(())
        })();
        if let Err(error) = done {
            self.failed.borrow_mut().push(error.to_string());
        }
    }

    fn sound(&self) -> TestResult {
        match self.failed.borrow().as_slice() {
            [] => Ok(()),
            failed => Err(format!("an edit failed: {failed:?}").into()),
        }
    }
}

/// How often each seam was passed.
#[derive(Default)]
struct Seams {
    made: Cell<usize>,
    moved: Cell<usize>,
    opened: Cell<usize>,
    read: Cell<usize>,
}

impl Seams {
    fn count(&self, step: &str) -> usize {
        let cell = match step {
            "made" => &self.made,
            "moved" => &self.moved,
            "opened" => &self.opened,
            "read" => &self.read,
            _ => return 0,
        };
        cell.set(cell.get() + 1);
        cell.get()
    }

    fn seen(&self) -> (usize, usize, usize) {
        (self.made.get(), self.moved.get(), self.opened.get())
    }
}

fn open(w: &World, force: bool, probe: &dyn Fn(&str)) -> TestResult<Opened> {
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    Ok(index::open_probed(&ws, Some(&git), force, probe)?)
}

/// The digest of the KB's pin as it is observed now.
fn pin(w: &World) -> TestResult<String> {
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let repo = ws.repo.as_ref().ok_or("the KB is under Git")?;
    Ok(index::observe(&ws, repo, &git)?.pin.digest)
}

/// Whether the index has `path` as it is on disk: the same size, or
/// neither has it.
fn agrees(conn: &Connection, w: &World, path: &str) -> TestResult<bool> {
    let stored: Option<u64> = conn
        .query_row("SELECT size FROM files WHERE path = ?1", [path], |r| {
            r.get(0)
        })
        .optional()?;
    let on_disk = std::fs::metadata(w.kb.join(path)).ok().map(|m| m.len());
    Ok(stored == on_disk)
}

fn has(conn: &Connection, path: &str) -> TestResult<bool> {
    Ok(
        conn.query_row("SELECT count(*) FROM files WHERE path = ?1", [path], |r| {
            r.get::<_, i64>(0)
        })? == 1,
    )
}

fn find(w: &World, word: &str) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::Find {
        text: word.to_owned(),
        filter: Filter::default(),
        signatures: false,
    }))
}

/// The index in place is the KB as it is: the next command finds the
/// word of edit `n` without a refresh, a verify finds it equal to a
/// rebuild, and it is one file with nothing beside it.
fn in_place_and_current(w: &World, n: usize) -> TestResult {
    let (text, exit) = find(w, &Edits::word(n))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains(&Edits::path(n)), "{text}");
    assert!(text.contains("index=fresh"), "{text}");
    let (text, exit) = verify(w)?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(index_files(w)?.len(), 1);
    assert_eq!(leftovers(w)?, Vec::<String>::new());
    Ok(())
}

#[test]
fn a_first_build_that_met_edits_is_put_in_place_at_the_kb_as_it_is() -> TestResult {
    let w = world(&[])?;
    let (edits, seams) = (Edits::default(), Seams::default());
    let opened = open(&w, false, &|step| {
        if seams.count(step) == 1 && step == "made" {
            edits.edit(&w, false);
        }
    })?;
    edits.sound()?;
    // One build, and one refresh of it; the index in place was not opened.
    assert_eq!(seams.seen(), (1, 1, 0));
    assert_eq!(opened.state, IndexState::Rebuilt);
    assert_eq!(opened.pin.digest, pin(&w)?, "the pin of the KB as it is");
    for path in [&Edits::path(1), "harbor/STATUS.md", "lantern/README.md"] {
        assert!(agrees(&opened.conn, &w, path)?, "{path}");
    }
    assert!(has(&opened.conn, &Edits::path(1))?);
    assert!(!has(&opened.conn, "lantern/README.md")?);
    drop(opened);
    in_place_and_current(&w, 1)
}

/// A rebuild beside an index in place, edits that are commits, and one
/// more edit before the build is refreshed: that refresh reads again and
/// brings it to the KB as it is.
#[test]
fn a_rebuild_follows_commits_and_an_edit_made_during_its_refresh() -> TestResult {
    let (w, file, _place) = built()?;
    let (edits, seams) = (Edits::default(), Seams::default());
    let opened = open(&w, true, &|step| match (step, seams.count(step)) {
        ("made", 1) => edits.edit(&w, true),
        ("moved", 1) => edits.edit(&w, false),
        _ => {}
    })?;
    edits.sound()?;
    assert_eq!(seams.seen(), (1, 1, 0), "one build, one refresh of it");
    assert_eq!(seams.read.get(), 2, "which read twice");
    assert_eq!(opened.state, IndexState::Rebuilt);
    assert_eq!(opened.pin.digest, pin(&w)?, "the pin of the KB as it is");
    for path in [
        &Edits::path(1),
        &Edits::path(2),
        "harbor/STATUS.md",
        "lantern/README.md",
    ] {
        assert!(agrees(&opened.conn, &w, path)?, "{path}");
    }
    assert!(has(&opened.conn, &Edits::path(2))?);
    assert_ne!(opened.file.as_deref(), Some(file.as_path()));
    assert!(!file.exists(), "the index that was replaced");
    drop(opened);
    in_place_and_current(&w, 2)
}

/// The KB changes during every read of every refresh of the build: five
/// refreshes of six reads each. The test stops editing after forty, so a
/// build without a bound would end and answer.
#[test]
fn a_build_is_refused_after_five_refreshes_that_each_met_an_edit() -> TestResult {
    let w = world(&[])?;
    let (edits, seams) = (Edits::default(), Seams::default());
    let refused = open(&w, false, &|step| {
        let nth = seams.count(step);
        if step == "made" || (step == "read" && nth <= 40) {
            edits.edit(&w, false);
        }
    });
    edits.sound()?;
    let said = match refused {
        Ok(opened) => return Err(format!("answered, {:?}", opened.state).into()),
        Err(error) => error.to_string(),
    };
    assert!(
        said.starts_with("refused: the KB kept changing while its index was built"),
        "{said}"
    );
    assert!(said.contains("5 refreshes"), "{said}");
    assert!(said.contains("Run the command again"), "{said}");
    // One build of a minute, not three.
    assert_eq!(seams.seen(), (1, 5, 0));
    assert_eq!(seams.read.get(), 30, "six reads in each refresh");
    // Nothing was put in place and nothing is left.
    assert!(w.index().is_err(), "an index is in place");
    assert_eq!(index_files(&w)?, Vec::<String>::new());
    assert_eq!(leftovers(&w)?, Vec::<String>::new());
    // On a KB that holds still the same command builds.
    let opened = open(&w, false, &|_| {})?;
    assert_eq!(opened.state, IndexState::Rebuilt);
    drop(opened);
    in_place_and_current(&w, 31)
}

/// The index in place is behind the KB, and the KB changes again during
/// every read of every refresh, six reads in each of three: no refresh is
/// stored, and the answer is from the index as it is. An edit before a
/// refresh begins costs it one more read and no more.
#[test]
fn a_refresh_that_loses_every_round_answers_from_the_index_and_says_behind() -> TestResult {
    let (w, file, _place) = built()?;
    let before = pin(&w)?;
    let (edits, seams) = (Edits::default(), Seams::default());
    edits.edit(&w, false);
    let opened = open(&w, false, &|step| {
        seams.count(step);
        if step == "read" {
            edits.edit(&w, false);
        }
    })?;
    edits.sound()?;
    assert_eq!(seams.seen(), (0, 0, 3), "three refreshes, no build");
    assert_eq!(seams.read.get(), 18, "six reads in each");
    // The last read that was compared came after eighteen edits: their
    // eighteen new files and the changed and the removed one.
    assert_eq!(opened.state, IndexState::Behind(20));
    assert_eq!(
        opened.pin.digest, before,
        "the pin the index was derived at"
    );
    assert_ne!(before, pin(&w)?);
    assert_eq!(opened.file.as_deref(), Some(file.as_path()));
    for n in 1..=19 {
        assert!(!has(&opened.conn, &Edits::path(n))?, "edit {n} was stored");
    }
    assert!(has(&opened.conn, "lantern/README.md")?);
    drop(opened);
    // A command on the KB at rest catches up.
    let (text, exit) = find(&w, &Edits::word(19))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains(&Edits::path(19)), "{text}");
    assert!(text.contains("index=refreshed:21"), "{text}");
    in_place_and_current(&w, 19)
}

/// An edit made before a refresh has begun to read costs it one more
/// read: it stores the KB as it is, in the same opening.
#[test]
fn an_edit_before_a_refresh_reads_is_caught_up_with_in_the_same_transaction() -> TestResult {
    let (w, file, _place) = built()?;
    let (edits, seams) = (Edits::default(), Seams::default());
    edits.edit(&w, false);
    let opened = open(&w, false, &|step| {
        if seams.count(step) == 1 && step == "opened" {
            edits.edit(&w, false);
        }
    })?;
    edits.sound()?;
    assert_eq!(seams.seen(), (0, 0, 1), "one opening");
    assert_eq!(seams.read.get(), 2, "two reads");
    // Two new files, and the changed and the removed one.
    assert_eq!(opened.state, IndexState::Refreshed(4));
    assert_eq!(opened.pin.digest, pin(&w)?, "the pin of the KB as it is");
    assert_eq!(opened.file.as_deref(), Some(file.as_path()));
    drop(opened);
    in_place_and_current(&w, 2)
}
