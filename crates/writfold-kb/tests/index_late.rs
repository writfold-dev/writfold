//! A hook of the guard that runs out of its time while it refreshes the
//! index (#1272). A harness ends a hook at its timeout and lets the call
//! through, so the hook stops by itself before that: the refresh stores
//! nothing, the index is as it was and nobody is kept out of it, and the
//! error says how far behind the index is and names the command that
//! brings it up to date.
//!
//! No test waits for a clock. A hook's time is over from the moment a
//! test begins a hook with no time at a seam of `index::open_probed`:
//! `file` before a changed file is read, `read` when all are read,
//! `derive` before a file is derived from the bytes that were read,
//! `derived` when all is derived and nothing is committed.
mod support;

use rusqlite::Connection;
use std::cell::RefCell;
use std::time::Duration;
use support::index::{built, journal, verify};
use support::{TestResult, World};
use writfold_kb::error::{KbError, KeptBehind};
use writfold_kb::index::wait::Whole;
use writfold_kb::index::{self, IndexState, Opened};
use writfold_kb::workspace::{GitTool, discover};

const FILES: [&str; 3] = [
    "harbor/STATUS.md",
    "harbor/LATE-ONE.md",
    "harbor/LATE-TWO.md",
];

/// A hook's time that no passing test uses up. A test whose hook finds
/// no answer fails when it is over, in place of going on for good.
const LONG: Duration = Duration::from_secs(60);

fn open(w: &World, probe: &dyn Fn(&str)) -> Result<Opened, KbError> {
    let mut ws = discover(Some(&w.kb), &w.base)?;
    ws.hook = true;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    index::open_probed(&ws, Some(&git), false, probe)
}

fn pin(file: &std::path::Path) -> TestResult<String> {
    let conn = Connection::open(file)?;
    Ok(conn.query_row("SELECT value FROM meta WHERE key = 'pin'", [], |r| r.get(0))?)
}

#[test]
fn a_hook_out_of_time_stores_nothing_of_its_refresh() -> TestResult {
    for seam in ["file", "read", "derive", "derived"] {
        let (w, file, _place) = built()?;
        let before = pin(&file)?;
        for name in FILES {
            std::fs::write(
                w.kb.join(name),
                format!("# Late\n\nThe word is lateword, {seam}.\n"),
            )?;
        }
        // The hook's time is over from the first time the seam is passed.
        let hook: RefCell<Option<Whole>> = RefCell::new(None);
        let after = RefCell::new(Vec::new());
        let ended = open(&w, &|step| {
            let mut hook = hook.borrow_mut();
            if hook.is_some() {
                after.borrow_mut().push(step.to_owned());
            } else if step == seam {
                *hook = Some(Whole::begin(Some(Duration::ZERO)));
            }
        });
        assert!(hook.borrow().is_some(), "{seam} was not passed");
        // It stops there: no further file is read, nothing is derived.
        assert_eq!(*after.borrow(), Vec::<String>::new(), "{seam}");
        match ended {
            Err(KbError::FarBehind { changed, kept }) => {
                assert_eq!((changed, kept), (FILES.len(), KeptBehind::Slow), "{seam}");
            }
            Err(other) => return Err(format!("{seam}: {other}").into()),
            Ok(opened) => return Err(format!("{seam}: {:?}", opened.state).into()),
        }
        // Nothing was stored, no journal is left, and the index is free:
        // a write to it begins at once.
        assert_eq!(pin(&file)?, before, "{seam}");
        assert!(!journal(&file).exists(), "{seam}: a journal was left");
        let other = Connection::open(&file)?;
        other.busy_timeout(Duration::ZERO)?;
        other.execute_batch("BEGIN IMMEDIATE; ROLLBACK")?;
        // The hook is over. A command brings the index up to date.
        drop(hook);
        let opened = open(&w, &|_| {})?;
        assert_eq!(opened.state, IndexState::Refreshed(FILES.len()), "{seam}");
        drop(opened);
        let (text, exit) = verify(&w)?;
        assert_eq!(exit, 0, "{seam}: {text}");
    }
    Ok(())
}

/// A hook that has time refreshes as a command does, and then reads the
/// index as current.
#[test]
fn a_hook_in_time_refreshes_as_a_command_does() -> TestResult {
    let (w, _file, _place) = built()?;
    std::fs::write(w.kb.join(FILES[0]), "# Late\n\nThe word is intimeword.\n")?;
    let hook = Whole::begin(Some(LONG));
    assert_eq!(open(&w, &|_| {})?.state, IndexState::Refreshed(1));
    assert_eq!(open(&w, &|_| {})?.state, IndexState::Fresh);
    drop(hook);
    Ok(())
}

/// The hook's error for an index that stayed behind.
fn far_behind(ended: Result<Opened, KbError>) -> TestResult<(usize, KeptBehind)> {
    match ended {
        Err(KbError::FarBehind { changed, kept }) => Ok((changed, kept)),
        Err(other) => Err(other.to_string().into()),
        Ok(opened) => Err(format!("{:?}", opened.state).into()),
    }
}

/// A command that finds another process writing the index answers from
/// the index as it is and says `behind`. A rule of the guard must not
/// decide from that: its hook looks again, and takes the index when the
/// other process is done.
#[test]
fn a_guard_hook_goes_on_while_another_process_writes_the_index() -> TestResult {
    let (w, file, _place) = built()?;
    std::fs::write(w.kb.join(FILES[0]), "# Late\n\nThe word is busyword.\n")?;
    let writer = Connection::open(&file)?;
    writer.execute_batch("BEGIN IMMEDIATE")?;
    // A command: behind, and said so.
    assert_eq!(open(&w, &|_| {})?.state, IndexState::Behind(1));
    // The hook: the other process lets go when the hook looks a third
    // time, and the hook refreshes then.
    let hook = Whole::begin(Some(LONG));
    let looks = std::cell::Cell::new(0);
    let failed = RefCell::new(Vec::new());
    let opened = open(&w, &|step| {
        if step == "opened" {
            looks.set(looks.get() + 1);
            if looks.get() == 3
                && let Err(error) = writer.execute_batch("ROLLBACK")
            {
                failed.borrow_mut().push(error.to_string());
            }
        }
    })?;
    assert_eq!(failed.into_inner(), Vec::<String>::new());
    assert_eq!(opened.state, IndexState::Refreshed(1));
    assert_eq!(looks.get(), 3);
    drop((opened, hook));
    // The other process writes for all of the hook's time: no answer.
    std::fs::write(w.kb.join(FILES[0]), "# Late\n\nThe word is busierword.\n")?;
    writer.execute_batch("BEGIN IMMEDIATE")?;
    let hook = Whole::begin(Some(Duration::from_millis(300)));
    let before = pin(&file)?;
    assert_eq!(far_behind(open(&w, &|_| {}))?, (1, KeptBehind::Busy));
    assert_eq!(pin(&file)?, before);
    drop(hook);
    let said = KbError::FarBehind {
        changed: 1,
        kept: KeptBehind::Busy,
    }
    .to_string();
    assert!(
        said.contains("1 files behind") && said.contains("`writfold kb brief`"),
        "{said}"
    );
    Ok(())
}

/// A command gives up after three refreshes that each met an edit, and
/// answers `behind`. A hook of the guard goes on: here the fifth round
/// meets no edit. When every round of its time meets one, it has no
/// answer.
#[test]
fn a_guard_hook_goes_on_while_the_kb_changes() -> TestResult {
    let (w, file, _place) = built()?;
    let rounds = &std::cell::Cell::new(0);
    let failed = &RefCell::new(Vec::new());
    let path = &w.kb.join(FILES[0]);
    let edit = |until: usize| {
        move |step: &str| {
            if step == "read" {
                rounds.set(rounds.get() + 1);
                let text = format!("# Late\n\nThe word is movingword{}.\n", rounds.get());
                if rounds.get() < until
                    && let Err(error) = std::fs::write(path, text)
                {
                    failed.borrow_mut().push(error.to_string());
                }
            }
        }
    };
    std::fs::write(w.kb.join(FILES[0]), "# Late\n\nThe word is movingword0.\n")?;
    let hook = Whole::begin(Some(LONG));
    let opened = open(&w, &edit(5))?;
    assert_eq!(opened.state, IndexState::Refreshed(1));
    assert_eq!(rounds.get(), 5, "a command has three");
    drop((opened, hook));
    std::fs::write(path, "# Late\n\nThe word is movingword once more.\n")?;
    let before = pin(&file)?;
    let hook = Whole::begin(Some(Duration::from_millis(300)));
    assert_eq!(
        far_behind(open(&w, &edit(usize::MAX)))?,
        (1, KeptBehind::Moving)
    );
    assert_eq!(pin(&file)?, before);
    drop(hook);
    assert_eq!(*failed.borrow(), Vec::<String>::new());
    Ok(())
}

/// Commit `pin` as the index's pin through `writer`, which holds the
/// write lock before and after, as a refresh of another process would.
fn commit(writer: &Connection, pin: &str) -> Result<(), String> {
    let stored =
        format!("UPDATE meta SET value = '{pin}' WHERE key = 'pin'; COMMIT; BEGIN IMMEDIATE");
    writer.execute_batch(&stored).map_err(|e| e.to_string())
}

/// On a KB that others keep writing, the index is never at the hook's
/// latest look. The hook decides from the KB as it was at a moment after
/// the call began: an index whose pin changed twice in the same file
/// since the hook first read it. One change is not enough.
#[test]
fn a_guard_hook_takes_the_second_commit_of_others_since_it_began() -> TestResult {
    let (w, file, _place) = built()?;
    std::fs::write(w.kb.join(FILES[0]), "# Late\n\nThe word is laterword.\n")?;
    let writer = Connection::open(&file)?;
    writer.execute_batch("BEGIN IMMEDIATE")?;
    let _hook = Whole::begin(Some(LONG));
    let looks = std::cell::Cell::new(0_usize);
    let failed = RefCell::new(Vec::new());
    let opened = open(&w, &|step| {
        if step == "opened" {
            looks.set(looks.get().saturating_add(1));
            let done = match looks.get() {
                2 => commit(&writer, "first"),
                5 => commit(&writer, "second"),
                _ => Ok(()),
            };
            failed.borrow_mut().extend(done.err());
        }
    })?;
    assert_eq!(failed.into_inner(), Vec::<String>::new());
    assert_eq!(
        (opened.state, opened.pin.digest.as_str()),
        (IndexState::Fresh, "second")
    );
    assert!((5..=6).contains(&looks.get()), "{}", looks.get());
    Ok(())
}

/// An index at a pin the hook observed itself, earlier in the same call,
/// is decided from after one commit: the KB was as the hook saw it.
#[test]
fn a_guard_hook_takes_an_index_at_a_pin_it_observed_itself() -> TestResult {
    let (w, file, _place) = built()?;
    let path = w.kb.join(FILES[0]);
    std::fs::write(&path, "# Late\n\nThe word is seenword.\n")?;
    let seen = {
        let ws = discover(Some(&w.kb), &w.base)?;
        let tool = GitTool::locate()?;
        let repo = ws.repo.as_ref().ok_or("no repository")?;
        index::observe(&ws, repo, &tool.admit()?)?.pin.digest
    };
    let writer = Connection::open(&file)?;
    writer.execute_batch("BEGIN IMMEDIATE")?;
    let _hook = Whole::begin(Some(LONG));
    let looks = std::cell::Cell::new(0_usize);
    let failed = RefCell::new(Vec::new());
    let opened = open(&w, &|step| {
        if step == "opened" {
            looks.set(looks.get().saturating_add(1));
            // The KB moves on after the hook's second look, and then
            // another process stores the state the hook saw before.
            let done = match looks.get() {
                2 => std::fs::write(&path, "# Late\n\nThe word is movedword.\n")
                    .map_err(|e| e.to_string()),
                3 => commit(&writer, &seen),
                _ => Ok(()),
            };
            failed.borrow_mut().extend(done.err());
        }
    })?;
    assert_eq!(failed.into_inner(), Vec::<String>::new());
    assert_eq!((opened.state, opened.pin.digest), (IndexState::Fresh, seen));
    assert!((3..=4).contains(&looks.get()), "{}", looks.get());
    Ok(())
}

/// The facts of one decision are read in one read transaction at the pin
/// that was accepted: an index written again since it was opened is not
/// read, and no other process stores while the decision reads.
#[test]
fn a_decision_reads_one_state_of_the_index() -> TestResult {
    use writfold_kb::session::Session;
    let (w, file, _place) = built()?;
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let other = Connection::open(&file)?;
    other.busy_timeout(Duration::ZERO)?;
    let write = "BEGIN IMMEDIATE; UPDATE meta SET value = value WHERE key = 'pin'";
    {
        let session = Session::for_decision(&ws, &tool, support::NOW)?;
        other.execute_batch(write)?;
        let stored = other.execute_batch("COMMIT").err();
        let stored = stored.ok_or("another process stored while a decision read")?;
        assert!(index::busy::is_busy(&stored), "{stored}");
        other.execute_batch("ROLLBACK")?;
        assert_eq!(pin(&file)?, session.pin.digest);
    }
    // The decision is over: the other process stores.
    other.execute_batch(write)?;
    other.execute_batch("COMMIT")?;
    // Written again between the opening and the transaction: not read.
    let session = Session::open(&ws, Some(&tool), false, support::NOW)?;
    other.execute_batch("UPDATE meta SET value = 'another' WHERE key = 'pin'")?;
    assert!(
        session.held()?.is_none(),
        "read at a pin that was not checked"
    );
    Ok(())
}
