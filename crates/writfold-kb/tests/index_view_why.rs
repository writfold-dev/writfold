//! Why a hook has no view of the index, and the tries it makes (#1441).
//!
//! A hook that got no view said nothing about it and opened the index
//! as before; in a comparison of 1,248 decisions one hook did that and
//! was then not decided, and nobody could say why. An error on the way
//! that can pass is now tried again, as a read that met an edit is, and
//! what there is in the end is a view or a reason.
mod support;

use std::cell::{Cell, RefCell};
use std::time::Duration;
use support::edits::write;
use support::index::{built, current};
use support::{TestResult, World, git};
use writfold_kb::Verb;
use writfold_kb::error::KbError;
use writfold_kb::index::lens::{Probe, Unseen};
use writfold_kb::index::wait::Whole;
use writfold_kb::index::{self, Opened};
use writfold_kb::workspace::{GitTool, discover};

/// A view, or why there is none.
type Sight = Result<Opened, Unseen>;

/// What a hook of the guard with a minute for its work gets for a view.
fn sight(w: &World, probe: Probe<'_>) -> TestResult<Sight> {
    let mut ws = discover(Some(&w.kb), &w.base)?;
    ws.hook = true;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let hook = Whole::begin(Some(Duration::from_secs(60)));
    let sight = index::lens::open(&ws, &git, (true, index::lens::BYTES), probe);
    drop(hook);
    Ok(sight)
}

/// Whether the view has `path` among its files.
fn has(sight: &Sight, path: &str) -> TestResult<bool> {
    let Ok(opened) = sight else {
        return Err("no view".into());
    };
    let found = opened.conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM files WHERE path = ?1)",
        [path],
        |row| row.get(0),
    )?;
    Ok(found)
}

/// An error that can pass, here a busy index at the first path, is
/// tried again, and the view is made. The KB is looked at again for
/// that try: a file written before the error is in the view after one
/// more read, not two.
#[test]
fn an_error_that_can_pass_is_tried_again() -> TestResult {
    let (w, _file, _place) = built()?;
    write(&w.kb, "notes/again.md", "# Again\n\nharbor-api\n")?;
    let (paths, reads) = (Cell::new(0_usize), Cell::new(0_usize));
    let sight = sight(&w, &|step| {
        reads.set(reads.get() + usize::from(step == "viewed"));
        if step == "path" {
            paths.set(paths.get() + 1);
            if paths.get() == 1 {
                std::fs::write(w.kb.join("notes/more.md"), "# More\n\nharbor-db\n")?;
                return Err(KbError::Busy(Duration::from_millis(1)));
            }
        }
        Ok(())
    })?;
    assert_eq!(reads.get(), 1, "one read after the error");
    assert!(has(&sight, "notes/again.md")? && has(&sight, "notes/more.md")?);
    Ok(())
}

/// An error that cannot pass is not tried again, and is the reason.
#[test]
fn an_error_that_cannot_pass_is_the_reason_at_once() -> TestResult {
    let (w, _file, _place) = built()?;
    write(&w.kb, "notes/again.md", "# Again\n\nharbor-api\n")?;
    let steps = Cell::new(0_usize);
    let sight = sight(&w, &|_| {
        steps.set(steps.get() + 1);
        Err(KbError::Mismatch("not this build's".into()))
    })?;
    assert_eq!(steps.get(), 1);
    let Err(why) = sight else {
        return Err("a view after an error that cannot pass".into());
    };
    assert_eq!(why, Unseen::Failed("index: not this build's".into()));
    assert_eq!(why.said().as_deref(), Some("index: not this build's"));
    Ok(())
}

/// An error in every try ends the tries, and the last one is the reason:
/// here a busy index, which the index says itself when it is opened.
#[test]
fn an_error_in_every_try_is_the_reason() -> TestResult {
    let (w, _file, _place) = built()?;
    write(&w.kb, "notes/again.md", "# Again\n\nharbor-api\n")?;
    let paths = Cell::new(0_usize);
    let sight = sight(&w, &|_| {
        paths.set(paths.get() + 1);
        Err(KbError::Busy(Duration::from_millis(1)))
    })?;
    assert_eq!(paths.get(), 6, "six tries");
    assert_eq!(sight.err(), Some(Unseen::Busy));
    Ok(())
}

/// A KB that is edited during each read is the reason, and an index at
/// the KB needs no view and gives none to say.
#[test]
fn a_kb_that_keeps_moving_and_an_index_at_the_kb_are_told_apart() -> TestResult {
    let (w, _file, _place) = built()?;
    let at = sight(&w, &|_| Ok(()))?;
    assert!(matches!(at, Err(Unseen::Unasked)));
    write(&w.kb, "notes/again.md", "# Again\n\nharbor-api\n")?;
    let rounds = Cell::new(0_usize);
    let moving = sight(&w, &|step| {
        if step == "viewed" {
            rounds.set(rounds.get() + 1);
            let text = format!("# Again\n\nharbor-api, round {}\n", rounds.get());
            std::fs::write(w.kb.join("notes/again.md"), text)?;
        }
        Ok(())
    })?;
    assert_eq!(rounds.get(), 6);
    let Err(why) = moving else {
        return Err("a view of a KB that moved during each read".into());
    };
    assert_eq!(why, Unseen::Moving);
    assert!(why.said().is_some());
    Ok(())
}

/// A build ends between the hook's read of the pointer and its opening
/// of the file the pointer named, and that file is gone: the hook reads
/// the pointer again and has its view over the new file. Before #1441 it
/// had none and said nothing, and opened an index that a build of some
/// seconds had left behind the KB.
#[test]
fn an_index_file_replaced_by_a_build_is_looked_for_again() -> TestResult {
    let (w, file, _place) = built()?;
    write(&w.kb, "notes/again.md", "# Again\n\nharbor-api\n")?;
    let (seams, failed) = (Cell::new(0_usize), RefCell::new(Vec::new()));
    let sight = sight(&w, &|step| {
        if step == "index" {
            seams.set(seams.get() + 1);
            if seams.get() == 1 {
                let rebuilt = w.run(&w.request(Verb::IndexRebuild));
                failed
                    .borrow_mut()
                    .extend(rebuilt.err().map(|e| e.to_string()));
                std::fs::write(w.kb.join("notes/more.md"), "# More\n\nharbor-db\n")?;
            }
        }
        Ok(())
    })?;
    assert_eq!(*failed.borrow(), Vec::<String>::new());
    assert!(!file.exists(), "the build left the old file");
    assert_ne!(current(&w)?, file);
    assert_eq!(seams.get(), 2, "the pointer was read again");
    assert!(has(&sight, "notes/more.md")?);
    Ok(())
}

/// A pointer to a file that is not there, with no build to change it:
/// no view and nothing to say, and the index is opened as before.
#[test]
fn a_pointer_to_a_file_that_is_gone_is_not_read_for_ever() -> TestResult {
    let (w, file, _place) = built()?;
    write(&w.kb, "notes/again.md", "# Again\n\nharbor-api\n")?;
    std::fs::remove_file(&file)?;
    let seams = Cell::new(0_usize);
    let sight = sight(&w, &|step| {
        seams.set(seams.get() + usize::from(step == "index"));
        Ok(())
    })?;
    assert_eq!(sight.err(), Some(Unseen::Unasked));
    assert_eq!(seams.get(), 1);
    Ok(())
}

/// A commit the index was stored at that the repository no longer has
/// cannot be compared with this one: that is the reason, and it is said.
#[test]
fn a_stored_commit_that_git_no_longer_has_is_the_reason() -> TestResult {
    let (w, _file, _place) = built()?;
    let before = git(
        &w.kb,
        &["for-each-ref", "--format=%(refname)", "refs/heads"],
    )?;
    git(&w.kb, &["checkout", "-q", "--orphan", "afresh"])?;
    git(&w.kb, &["commit", "-q", "-m", "afresh"])?;
    for name in before.lines() {
        git(&w.kb, &["update-ref", "-d", name])?;
    }
    git(&w.kb, &["reflog", "expire", "--expire=now", "--all"])?;
    git(&w.kb, &["gc", "-q", "--prune=now"])?;
    let Err(why) = sight(&w, &|_| Ok(()))? else {
        return Err("a view over a commit that is gone".into());
    };
    assert_eq!(why, Unseen::Uncompared);
    assert!(
        why.said()
            .is_some_and(|said| said.starts_with("Git cannot compare"))
    );
    Ok(())
}

/// Another process holds the index for a moment, so that not even a
/// read gets in: the hook waits within its time and decides through its
/// view.
#[test]
fn an_index_that_is_busy_for_a_moment_is_waited_for() -> TestResult {
    let (w, file, _place) = built()?;
    write(&w.kb, "notes/again.md", "# Again\n\nharbor-api\n")?;
    let writer = rusqlite::Connection::open(&file)?;
    writer.execute_batch("BEGIN EXCLUSIVE")?;
    let held = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        writer.execute_batch("COMMIT")
    });
    let began = std::time::Instant::now();
    let sight = sight(&w, &|_| Ok(()))?;
    let waited = began.elapsed();
    held.join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
    assert!(has(&sight, "notes/again.md")?);
    assert!(waited >= Duration::from_millis(300), "{waited:?}");
    Ok(())
}
