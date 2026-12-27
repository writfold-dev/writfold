//! A takeover (#1357) beside a writer of the sibling, on a full disk and
//! under kills: it ends in no index or a whole one, and nothing is left.
mod support;

use rusqlite::Connection;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use support::TestResult;
use support::sibling::{bounds, main_only, take_with};
use writfold_kb::Verb;
use writfold_kb::error::KbError;
use writfold_kb::index::takeover;
use writfold_kb::index::{self, IndexState};
use writfold_kb::workspace::{GitTool, discover};

#[test]
fn a_sibling_a_writer_holds_is_not_waited_for_past_the_bound() -> TestResult {
    let two = main_only()?;
    two.add("HEAD")?;
    let writer = Connection::open(two.w.index()?)?;
    writer.execute_batch("BEGIN EXCLUSIVE")?;
    let room = |_: &Path| Ok(u64::MAX);
    assert!(take_with(&two, &bounds(&room), &|_| {})?.is_none());
    assert_eq!(two.leftovers(), Vec::<String>::new());
    writer.execute_batch("ROLLBACK")?;
    assert!(take_with(&two, &bounds(&room), &|_| {})?.is_some());
    two.equal()
}

/// A writer that begins during the copy cannot commit until the copy is
/// made, and what it writes is not in it.
#[test]
fn a_writer_waits_for_the_copy() -> TestResult {
    let two = main_only()?;
    two.add("HEAD")?;
    let file = two.w.index()?;
    let writer = Connection::open(&file)?;
    writer.busy_timeout(Duration::from_millis(20))?;
    let refused = RefCell::new(None);
    let room = |_: &Path| Ok(u64::MAX);
    let opened = take_with(&two, &bounds(&room), &|step| {
        if step == "copied" && refused.borrow().is_none() {
            let wrote = writer
                .execute_batch("BEGIN IMMEDIATE; INSERT INTO meta VALUES ('during', 'x'); COMMIT;");
            *refused.borrow_mut() = Some(wrote.is_err());
        }
    })?
    .ok_or("taken")?;
    assert_eq!(
        *refused.borrow(),
        Some(true),
        "the writer committed during the copy"
    );
    writer.execute_batch("COMMIT")?;
    let held: i64 =
        opened
            .conn
            .query_row("SELECT count(*) FROM meta WHERE key = 'during'", [], |r| {
                r.get(0)
            })?;
    assert_eq!(held, 0);
    assert_eq!(opened.state, IndexState::Refreshed(0));
    Ok(())
}

/// The first command in the tree: whether it took the sibling over, and
/// the state it answered from.
fn first(tree: &Path, probe: &dyn Fn(&str)) -> Result<(bool, IndexState), String> {
    let opened = || -> TestResult<(bool, IndexState)> {
        let ws = discover(Some(tree), tree)?;
        let tool = GitTool::locate()?;
        let git = tool.admit()?;
        let opened = index::open_probed(&ws, Some(&git), false, probe)?;
        Ok((opened.taken.is_some(), opened.state))
    };
    opened().map_err(|error| error.to_string())
}

/// Two commands that find no index in the same new work tree: one holds
/// the build lock and copies, the other waits for it and uses what it put
/// there.
#[test]
fn of_two_commands_at_once_one_takes_and_the_other_waits_for_it() -> TestResult {
    let two = main_only()?;
    two.add("HEAD")?;
    let other = RefCell::new(None);
    let taken = first(&two.tree, &|step| {
        if step == "copied" && other.borrow().is_none() {
            let tree = two.tree.clone();
            let second = std::thread::spawn(move || first(&tree, &|_| {}));
            std::thread::sleep(Duration::from_millis(300));
            assert!(!second.is_finished(), "it did not wait");
            *other.borrow_mut() = Some(second);
        }
    })?;
    assert_eq!(taken, (true, IndexState::Refreshed(0)));
    let second = other.into_inner().ok_or("a second command")?;
    let second = second
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
    assert_eq!(second, (false, IndexState::Fresh));
    let mut held = two.names();
    held.retain(|n| n.ends_with(".sqlite"));
    assert_eq!(held.len(), 1, "{held:?}");
    two.equal()
}

/// Where the file system keeps no lock, the read transaction is not to be
/// trusted and the copy is checked.
#[test]
fn without_locks_the_copy_is_checked() -> TestResult {
    let two = main_only()?;
    support::index::disagreeing(&two.w.index()?)?;
    two.add("HEAD")?;
    let room = |_: &Path| Ok(u64::MAX);
    let mut unlocked = bounds(&room);
    unlocked.locks = false;
    assert!(take_with(&two, &unlocked, &|_| {})?.is_none());
    assert_eq!(two.leftovers(), Vec::<String>::new());
    assert!(take_with(&two, &bounds(&room), &|_| {})?.is_some());
    Ok(())
}

/// A sibling whose pointer moved during the takeover is not passed on.
#[test]
fn a_sibling_replaced_during_the_takeover_is_not_made_current() -> TestResult {
    let two = main_only()?;
    let file = two.w.index()?;
    let pointer = index::place::Place::beside(&file)
        .ok_or("an index file name")?
        .pointer();
    two.add("HEAD")?;
    let room = |_: &Path| Ok(u64::MAX);
    let opened = take_with(&two, &bounds(&room), &|step| {
        if step == "compared" {
            assert!(std::fs::write(&pointer, "replaced\n").is_ok());
        }
    })?;
    assert!(opened.is_none());
    let mut held = two.names();
    held.retain(|n| !n.ends_with(".lock"));
    assert_eq!(held, Vec::<String>::new());
    Ok(())
}

#[test]
fn a_disk_without_room_is_said_and_nothing_is_left() -> TestResult {
    let two = main_only()?;
    two.add("HEAD")?;
    let full = |_: &Path| Ok(1 << 20);
    let error = take_with(&two, &bounds(&full), &|_| {})
        .err()
        .ok_or("an error")?;
    let said = error.to_string();
    assert!(
        matches!(error.downcast_ref::<KbError>(), Some(KbError::Full(_))),
        "{said}"
    );
    assert!(said.contains("worktrees/second/writfold"), "{said}");
    let mut held = two.names();
    held.retain(|n| !n.ends_with(".lock"));
    assert_eq!(held, Vec::<String>::new());
    Ok(())
}

#[test]
fn room_is_the_copy_and_what_its_refresh_needs() {
    assert!(takeover::fits(1 << 30, (1 << 30) + (1 << 28)));
    assert!(!takeover::fits(1 << 30, (1 << 30) + (1 << 28) - 1));
    assert!(!takeover::fits(1 << 20, 1 << 26));
}

const CHILD: &str = "WRITFOLD_KB_SIBLING_CHILD";
const STEP: &str = "WRITFOLD_KB_SIBLING_STEP";

/// The child: one first command that aborts after a step. Does nothing
/// unless the parent set the environment.
#[test]
fn child() -> TestResult {
    let Ok(tree) = std::env::var(CHILD) else {
        return Ok(());
    };
    let tree = PathBuf::from(tree);
    let ws = discover(Some(&tree), &tree)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let stop = std::env::var(STEP)?;
    index::open_probed(&ws, Some(&git), false, &|step| {
        if step == stop {
            std::process::abort();
        }
    })?;
    Ok(())
}

/// A copier killed at any step leaves no index or a whole one; the next
/// command answers, and a sweep takes what is left.
#[test]
fn a_takeover_killed_at_any_step_leaves_no_index_or_a_whole_one() -> TestResult {
    for step in ["copied", "compared", "built", "named", "written", "pointed"] {
        let two = main_only()?;
        two.add("HEAD")?;
        let status = Command::new(std::env::current_exe()?)
            .args(["--exact", "child", "--nocapture", "--test-threads", "1"])
            .env(CHILD, &two.tree)
            .env(STEP, step)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?;
        assert!(!status.success(), "the takeover at {step} did not stop");
        let pointed = two.names().iter().any(|n| n.ends_with(".current"));
        assert_eq!(pointed, step == "pointed", "{step}: the pointer");
        let (text, exit) = two.run(Verb::IndexStatus)?;
        assert_eq!(exit, 0, "{step}: {text}");
        let state = if pointed { "[fresh]" } else { "[refreshed:0]" };
        assert!(text.contains(state), "{step}: {text}");
        // The verify holds the build lock, so it sweeps what the kill left.
        two.equal()?;
        let mut held = two.names();
        held.retain(|n| n.ends_with(".sqlite"));
        assert_eq!(held.len(), 1, "{step}: {held:?}");
    }
    Ok(())
}
