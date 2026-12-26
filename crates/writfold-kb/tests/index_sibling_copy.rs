//! The copy of a sibling's index (#1357, #1533) is the file as its own work
//! tree reads it: a writer in the middle, a log beside it or a file cut
//! short is never copied as an index.
mod support;

use rusqlite::{Connection, ErrorCode};
use std::path::{Path, PathBuf};
use std::time::Duration;
use support::sibling::{Two, main_only};
use support::{TestResult, git};
use writfold_kb::index::place::Place;
use writfold_kb::index::schema::{EXTRACTOR, SCHEMA};
use writfold_kb::index::sibling::{self, NotCopied, Sibling};

const WAIT: Duration = Duration::from_millis(50);

/// The main tree's index, as the second work tree finds it.
fn found(two: &Two) -> Result<(Sibling, PathBuf, PathBuf), Box<dyn std::error::Error>> {
    two.add("HEAD")?;
    let git_dir = two.w.kb.join(".git/worktrees/second");
    let head = git(&two.tree, &["rev-parse", "HEAD"])?;
    let place = Place::named(&git_dir, "", SCHEMA, EXTRACTOR)?;
    let from = sibling::choose(&place, &git_dir, Some(&head)).ok_or("a sibling")?;
    Ok((from, two.w.index()?, two.w.base.join("copy")))
}

fn copy(from: &Sibling, to: &Path, probe: &dyn Fn(&str)) -> Result<(), NotCopied> {
    let _ = std::fs::remove_file(to);
    from.copy(to, WAIT, &|| false, probe)
}

fn refused(done: Result<(), NotCopied>) -> String {
    match done {
        Err(NotCopied::Sibling(why)) => why,
        other => format!("not refused: {}", other.is_ok()),
    }
}

/// A writer with a cache of one page: what it writes is in the file before
/// it commits.
fn writing(file: &Path) -> Result<Connection, rusqlite::Error> {
    let writer = Connection::open(file)?;
    writer.busy_timeout(Duration::ZERO)?;
    writer.execute_batch(
        "PRAGMA cache_size = 1; BEGIN IMMEDIATE;
         CREATE TABLE half(x);
         INSERT INTO half WITH RECURSIVE n(i) AS
             (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
             SELECT zeroblob(500) FROM n",
    )?;
    Ok(writer)
}

#[test]
fn no_writer_commits_while_the_file_is_copied() -> TestResult {
    let two = main_only()?;
    let (from, file, to) = found(&two)?;
    let before = std::fs::read(&file)?;
    let refusals = std::cell::Cell::new(0);
    let probe = |_: &str| {
        let written = Connection::open(&file).and_then(|writer| {
            writer.busy_timeout(Duration::ZERO)?;
            writer.execute_batch("CREATE TABLE late(x)")
        });
        let code = written.err().and_then(|e| e.sqlite_error_code());
        refusals.set(refusals.get() + usize::from(code == Some(ErrorCode::DatabaseBusy)));
    };
    assert!(copy(&from, &to, &probe).is_ok());
    assert!(refusals.get() > 0);
    assert_eq!(std::fs::read(&to)?, before);
    Ok(())
}

#[test]
fn a_writer_in_the_middle_is_not_copied() -> TestResult {
    let two = main_only()?;
    let (from, file, to) = found(&two)?;
    let before = std::fs::read(&file)?;
    let writer = writing(&file)?;
    assert_ne!(std::fs::read(&file)?, before, "nothing is in the file yet");
    refused(copy(&from, &to, &|_| {}));
    assert!(!to.exists());
    writer.execute_batch("ROLLBACK")?;
    drop(writer);
    assert!(copy(&from, &to, &|_| {}).is_ok());
    assert_eq!(std::fs::read(&to)?, before);
    Ok(())
}

/// A writer that died leaves half of its write in the file and the pages it
/// replaced in the journal: the reader puts them back before the copy.
#[test]
fn what_a_dead_writer_left_is_rolled_back_first() -> TestResult {
    let two = main_only()?;
    let (from, file, to) = found(&two)?;
    let before = std::fs::read(&file)?;
    let journal = PathBuf::from(format!("{}-journal", file.display()));
    let writer = writing(&file)?;
    let (half, replaced) = (std::fs::read(&file)?, std::fs::read(&journal)?);
    writer.execute_batch("ROLLBACK")?;
    drop(writer);
    std::fs::write(&file, &half)?;
    std::fs::write(&journal, replaced)?;
    assert!(copy(&from, &to, &|_| {}).is_ok());
    assert_eq!(std::fs::read(&to)?, before);
    Ok(())
}

#[test]
fn a_file_with_a_write_ahead_log_is_not_copied() -> TestResult {
    let two = main_only()?;
    let (from, file, to) = found(&two)?;
    let writer = Connection::open(&file)?;
    let mode: String = writer.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    assert_eq!(mode, "wal");
    writer.execute_batch("PRAGMA wal_autocheckpoint = 0; CREATE TABLE logged(x)")?;
    assert!(
        PathBuf::from(format!("{}-wal", file.display()))
            .metadata()?
            .len()
            > 0
    );
    refused(copy(&from, &to, &|_| {}));
    assert!(!to.exists());
    Ok(())
}

#[test]
fn a_file_cut_short_is_not_copied() -> TestResult {
    let two = main_only()?;
    let (from, file, to) = found(&two)?;
    let length = file.metadata()?.len();
    for short in [length - 4096, length - 1, 50] {
        let cut = std::fs::OpenOptions::new().write(true).open(&file)?;
        cut.set_len(short)?;
        refused(copy(&from, &to, &|_| {}));
    }
    Ok(())
}

/// A program that does not ask SQLite for the lock changes the file during
/// the copy: its length or its header then differ, and the copy is dropped.
#[test]
fn a_file_that_changes_under_the_copy_is_not_taken() -> TestResult {
    for change in ["grown", "cut", "counted"] {
        let two = main_only()?;
        let (from, file, to) = found(&two)?;
        let length = file.metadata()?.len();
        let probe = |_: &str| {
            use std::os::unix::fs::FileExt;
            let Ok(raw) = std::fs::OpenOptions::new().write(true).open(&file) else {
                return;
            };
            let done = match change {
                "grown" => raw.set_len(length + 4096),
                "cut" => raw.set_len(length - 4096),
                // The change counter and the number it is valid for.
                _ => raw
                    .write_all_at(&[9, 9, 9, 9], 24)
                    .and_then(|()| raw.write_all_at(&[9, 9, 9, 9], 92)),
            };
            assert!(done.is_ok(), "{change}");
        };
        // The descriptor `raw` closes drops the reader's lock: no matter,
        // no writer of SQLite runs here.
        let why = refused(copy(&from, &to, &probe));
        assert!(
            why.contains("under the copy") || why.contains("states"),
            "{change}: {why}"
        );
    }
    Ok(())
}

/// How often [`locks`] reads the list before it says there is no lock.
#[cfg(target_os = "linux")]
const LOOKS: usize = 200;

/// How many POSIX locks this process holds on `file`, as Linux lists them.
#[cfg(target_os = "linux")]
fn locks(file: &Path) -> Result<usize, std::io::Error> {
    use std::os::unix::fs::MetadataExt;
    let node = format!(":{}", file.metadata()?.ino());
    let me = std::process::id().to_string();
    let held = |line: &&str| {
        let mut words = line.split_whitespace().skip(4);
        words.next() == Some(me.as_str()) && words.next().is_some_and(|at| at.ends_with(&node))
    };
    // The list is given in pieces, and an entry is skipped when other
    // programs lock and unlock between two of them (#1645): it can hide a
    // lock and never makes one up, so none is only said after many reads.
    let mut count = 0;
    for _ in 0..LOOKS {
        count = std::fs::read_to_string("/proc/locks")?
            .lines()
            .filter(held)
            .count();
        if count > 0 {
            break;
        }
    }
    Ok(count)
}

/// Closing a descriptor of a file drops every POSIX lock the process has on
/// it, and another thread of this process may be reading or writing that
/// file through SQLite: the copy leaves its lock in place.
#[cfg(target_os = "linux")]
#[test]
fn a_copy_takes_no_lock_from_another_connection_of_the_process() -> TestResult {
    let two = main_only()?;
    let (from, file, to) = found(&two)?;
    let reading = Connection::open(&file)?;
    reading.execute_batch("BEGIN; SELECT count(*) FROM meta")?;
    assert!(locks(&file)? > 0, "no lock to lose");
    assert!(copy(&from, &to, &|_| {}).is_ok());
    assert!(locks(&file)? > 0, "the copy released the reader's lock");
    Ok(())
}

/// Two threads copy the same sibling at once, as a command of the agent and
/// the operator's look may: the second waits for the first, whose lock
/// stays until its copy is made.
#[cfg(target_os = "linux")]
#[test]
fn two_threads_copy_one_sibling_one_after_the_other() -> TestResult {
    let two = main_only()?;
    let (from, file, to) = found(&two)?;
    let before = std::fs::read(&file)?;
    let second = two.w.base.join("second-copy");
    let (done, told) = std::sync::mpsc::channel();
    let started = std::cell::Cell::new(false);
    std::thread::scope(|scope| {
        let (from, second) = (&from, &second);
        let probe = |_: &str| {
            if started.replace(true) {
                return;
            }
            let done = done.clone();
            scope.spawn(move || done.send(copy(from, second, &|_| {}).is_ok()));
            let early = told.recv_timeout(Duration::from_millis(500));
            assert!(early.is_err(), "the second did not wait: {early:?}");
            assert!(
                locks(&file).is_ok_and(|held| held > 0),
                "the lock of the first copy is gone"
            );
        };
        assert!(copy(from, &to, &probe).is_ok());
        assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok(true));
    });
    assert_eq!(std::fs::read(&to)?, before);
    assert_eq!(std::fs::read(&second)?, before);
    Ok(())
}
