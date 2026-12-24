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
