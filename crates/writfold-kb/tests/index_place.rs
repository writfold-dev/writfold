//! A file of its own for each rebuild of the index, found through a
//! pointer (#1226, `index::place`).
//!
//! No database file is renamed over or given a name that was used before,
//! so no process finds another file's rollback journal beside the file it
//! holds: a reader that outlives a rebuild keeps its answer, and the
//! journal of a process writing the new index stays where it is. A swap
//! that is killed at any step leaves an index that answers and equals a
//! rebuild. Whether a file has an owner is asked of the kernel (the build
//! lock, a file's own write lock), never of a process id.
mod support;

use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use support::{TestResult, World, world};
use writfold_kb::error::KbError;
use writfold_kb::index::lock::{self, Wait};
use writfold_kb::index::place::Place;
use writfold_kb::{Verb, index};

fn dir(w: &World) -> PathBuf {
    w.kb.join(".git/writfold")
}

fn names(w: &World, keep: impl Fn(&str) -> bool) -> TestResult<Vec<String>> {
    let mut found: Vec<String> = std::fs::read_dir(dir(w))?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| keep(n))
        .collect();
    found.sort();
    Ok(found)
}

/// Every index file in the directory, named by a pointer or not.
fn index_files(w: &World) -> TestResult<Vec<String>> {
    names(w, |n| n.starts_with("kb-index-") && n.ends_with(".sqlite"))
}

fn leftovers(w: &World) -> TestResult<Vec<String>> {
    names(w, |n| n.ends_with(".tmp") || n.ends_with("-journal"))
}

fn pointer(w: &World) -> TestResult<PathBuf> {
    let found = names(w, |n| n.ends_with(".current"))?;
    match found.as_slice() {
        [one] => Ok(dir(w).join(one)),
        other => Err(format!("pointers: {other:?}").into()),
    }
}

/// The index file the pointer names.
fn current(w: &World) -> TestResult<PathBuf> {
    w.index()
}

fn status(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::IndexStatus))
}

fn verify(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::IndexVerify))
}

fn built() -> TestResult<(World, PathBuf, Place)> {
    let w = world(&[])?;
    let (text, exit) = status(&w)?;
    assert_eq!(exit, 0, "{text}");
    let file = current(&w)?;
    let place = Place::beside(&file).ok_or("an index file name")?;
    assert_eq!(place.current().as_deref(), Some(file.as_path()));
    Ok((w, file, place))
}

/// Where SQLite keeps the rollback journal of a write to `file`.
fn journal(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push("-journal");
    PathBuf::from(name)
}

/// The first line of SQLite's own check of the whole file.
fn integrity(conn: &Connection) -> TestResult<String> {
    Ok(conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?)
}

fn files(conn: &Connection) -> TestResult<(i64, i64)> {
    Ok(
        conn.query_row("SELECT count(*), sum(size) FROM files", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?,
    )
}

/// A finished build beside the index, as a rebuild leaves it before it is
/// put in place: the content of `file` and more pages than it.
fn rebuilt(place: &Place, file: &Path) -> TestResult<PathBuf> {
    let temporary = place.temporary("rebuild");
    std::fs::copy(file, &temporary)?;
    Connection::open(&temporary)?.execute_batch(
        "CREATE TABLE grown(x);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
         INSERT INTO grown SELECT hex(randomblob(200)) FROM n;",
    )?;
    Ok(temporary)
}

/// A second connection in the middle of a write to `file`: with a cache
/// of one page, its journal is on disk and some of its pages are in the
/// file already.
fn mid_write(file: &Path) -> TestResult<Connection> {
    let conn = Connection::open(file)?;
    conn.execute_batch(
        "PRAGMA cache_size = 1;
         BEGIN IMMEDIATE;
         UPDATE files SET size = size + 1;
         UPDATE refs SET line = line + 1;",
    )?;
    assert!(journal(file).exists(), "the writer has a journal");
    Ok(conn)
}

/// More KB for the next rebuild, so that its file differs from the last.
fn grow(w: &World) -> TestResult {
    for n in 0..40 {
        std::fs::write(
            w.kb.join(format!("harbor/grown-{n}.md")),
            format!(
                "# Grown {n}\n\n{}\n",
                "More text for the index. ".repeat(200)
            ),
        )?;
    }
    Ok(())
}

/// The reproduction of #1226. Renamed over, the reader found the writer's
/// journal at the path it shared with the new file, rolled it into the
/// old file it held, answered with other rows and no error, and deleted
/// the journal of a writer that was still writing.
#[test]
fn a_reader_that_outlives_a_rebuild_keeps_its_answer_and_the_writers_journal() -> TestResult {
    let (w, file, _place) = built()?;
    let reader = Connection::open(&file)?;
    let before = files(&reader)?;
    grow(&w)?;
    let (text, exit) = w.run(&w.request(Verb::IndexRebuild))?;
    assert_eq!(exit, 0, "{text}");
    let new = current(&w)?;
    assert_ne!(new, file, "the rebuild has a name of its own");
    assert!(!file.exists(), "the replaced file is unlinked at once");
    let writer = mid_write(&new)?;
    // The reader reads again, on the connection it had.
    assert_eq!(files(&reader)?, before, "the reader's answer changed");
    assert_eq!(integrity(&reader)?, "ok");
    assert!(
        journal(&new).exists(),
        "the journal of the process writing the new index was removed"
    );
    writer.execute_batch("ROLLBACK")?;
    drop(writer);
    assert_ne!(
        files(&Connection::open(&new)?)?,
        before,
        "the rebuild holds more"
    );
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

/// SQLite's behaviour, held here so that a later SQLite cannot drop it
/// unnoticed: a write to a file that left its path is refused before a
/// journal is made for it (`databaseIsUnmoved` in `pager_open_journal`).
#[test]
fn a_process_that_holds_a_replaced_index_cannot_write_it() -> TestResult {
    let (w, file, place) = built()?;
    let old = Connection::open(&file)?;
    let temporary = rebuilt(&place, &file)?;
    let new = place.put(&temporary, Duration::from_millis(50))?;
    assert_eq!(current(&w)?, new);
    assert!(!file.exists() && !temporary.exists());
    let refused = old
        .execute_batch("BEGIN IMMEDIATE; UPDATE files SET size = size + 1;")
        .err();
    assert!(
        refused.as_ref().is_some_and(index::busy::moved),
        "{refused:?}"
    );
    assert!(!file.exists() && !journal(&file).exists());
    assert_eq!(index_files(&w)?.len(), 1);
    Ok(())
}

#[test]
fn a_rebuild_is_not_put_in_place_while_another_process_writes() -> TestResult {
    let (w, file, place) = built()?;
    let temporary = rebuilt(&place, &file)?;
    let writer = mid_write(&file)?;
    let refused = place.put(&temporary, Duration::from_millis(50));
    assert!(
        matches!(&refused, Err(KbError::Refused(why)) if why.contains("another process is writing the index")),
        "{refused:?}"
    );
    assert_eq!(current(&w)?, file, "the pointer names the same file");
    assert!(file.exists() && !temporary.exists());
    assert!(journal(&file).exists(), "the writer keeps its journal");
    writer.execute_batch("ROLLBACK")?;
    drop(writer);
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

#[test]
fn a_dead_writers_journal_goes_with_its_file() -> TestResult {
    let (w, file, place) = built()?;
    let temporary = rebuilt(&place, &file)?;
    // A writer killed in the middle of its write: its journal stays, and
    // nothing holds the file. (The copy is taken with the writer alive, as
    // a kill leaves both files.)
    let writer = mid_write(&file)?;
    let (dead, dead_journal) = (dir(&w).join("dead"), dir(&w).join("dead-journal"));
    std::fs::copy(&file, &dead)?;
    std::fs::copy(journal(&file), &dead_journal)?;
    writer.execute_batch("ROLLBACK")?;
    drop(writer);
    std::fs::rename(&dead, &file)?;
    std::fs::rename(&dead_journal, journal(&file))?;
    let new = place.put(&temporary, Duration::from_millis(50))?;
    assert_eq!(leftovers(&w)?, Vec::<String>::new());
    assert_eq!(index_files(&w)?.len(), 1);
    let conn = Connection::open(&new)?;
    assert_eq!(integrity(&conn)?, "ok");
    let rows: i64 = conn.query_row("SELECT count(*) FROM grown", [], |r| r.get(0))?;
    assert_eq!(rows, 2000, "the rebuild is whole");
    Ok(())
}

/// A pointer that names no index of this KB root and build is no pointer:
/// one build, never an error, and never a file outside the directory.
#[test]
fn a_missing_empty_or_foreign_pointer_is_no_index() -> TestResult {
    let (w, file, _place) = built()?;
    let pointer = pointer(&w)?;
    let name = |file: &Path| -> String {
        file.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let outside = w.base.join("outside.sqlite");
    std::fs::copy(&file, &outside)?;
    for what in [
        "missing",
        "empty",
        "a path",
        "a path upwards",
        "another root",
        "another build",
        "a file that is gone",
    ] {
        let now = current(&w)?;
        match what {
            "missing" => std::fs::remove_file(&pointer)?,
            "empty" => std::fs::write(&pointer, "")?,
            "a path" => std::fs::write(&pointer, format!("{}\n", outside.display()))?,
            "a path upwards" => std::fs::write(&pointer, "../../../outside.sqlite\n")?,
            "another root" => std::fs::write(
                &pointer,
                format!("{}\n", name(&now).replacen("kb-index-", "kb-index-0", 1)),
            )?,
            "another build" => {
                let mut other = name(&now);
                other.replace_range(22..30, "00000000");
                std::fs::write(&pointer, format!("{other}\n"))?;
            }
            _ => std::fs::remove_file(&now)?,
        }
        let (text, exit) = status(&w)?;
        assert_eq!(exit, 0, "{what}: {text}");
        assert!(text.contains("[rebuilt]"), "{what}: {text}");
        assert!(current(&w)?.is_file(), "{what}: the pointer names a file");
        assert_eq!(
            index_files(&w)?.len(),
            1,
            "{what}: the file no pointer names went"
        );
        let (text, exit) = status(&w)?;
        assert!(exit == 0 && text.contains("[fresh]"), "{what}: {text}");
    }
    assert!(
        outside.exists(),
        "a file outside the directory is not touched"
    );
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

/// A process that opened the index just before a rebuild took its place
/// and then refreshes it: SQLite refuses the write to the file that left
/// its path, and the command goes on with the index the pointer names.
#[test]
fn a_refresh_of_a_replaced_index_goes_on_with_the_current_one() -> TestResult {
    use writfold_kb::workspace::{GitTool, discover};
    let (w, file, place) = built()?;
    grow(&w)?;
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let put = std::cell::RefCell::new(None);
    let opened = index::open_probed(&ws, Some(&git), false, &|step| {
        if step == "opened" && put.borrow().is_none() {
            let done = rebuilt(&place, &file)
                .map_err(|e| e.to_string())
                .and_then(|t| {
                    place
                        .put(&t, Duration::from_millis(50))
                        .map_err(|e| e.to_string())
                });
            *put.borrow_mut() = Some(done);
        }
    })?;
    let new = put.into_inner().ok_or("the probe ran")??;
    assert_eq!(opened.file.as_deref(), Some(new.as_path()));
    assert_eq!(opened.state, index::IndexState::Refreshed(40));
    assert!(!file.exists());
    drop(opened);
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

/// A verify's repair holds the write lock of the file it compared, which
/// says nothing about the pointer: when a rebuild has put a newer index
/// in place meanwhile, the older rebuild must not replace it.
#[test]
fn a_repair_whose_index_was_replaced_meanwhile_replaces_nothing() -> TestResult {
    let (w, file, place) = built()?;
    Connection::open(&file)?.execute_batch(
        "UPDATE files SET parse_error = 'corrupt' WHERE path = (SELECT min(path) FROM files)",
    )?;
    let put = std::cell::RefCell::new(None);
    let output = writfold_kb::index_verify_with(&w.request(Verb::IndexVerify), &|| {}, &|| {
        // The comparison is made; a rebuild takes the index's place before
        // the repair looks again. The file compared is kept (as if another
        // process still wrote it), so only the pointer tells.
        let kept = dir(&w).join("kept");
        let done = std::fs::hard_link(&file, &kept)
            .map_err(|e| e.to_string())
            .and_then(|()| rebuilt(&place, &file).map_err(|e| e.to_string()))
            .and_then(|t| {
                place
                    .put(&t, Duration::from_millis(50))
                    .map_err(|e| e.to_string())
            })
            .and_then(|new| {
                std::fs::rename(&kept, &file)
                    .map(|()| new)
                    .map_err(|e| e.to_string())
            });
        *put.borrow_mut() = Some(done);
    })?;
    let new = put.into_inner().ok_or("the hook ran")??;
    assert_eq!(
        current(&w)?,
        new,
        "the newer index was replaced: {}",
        output.text
    );
    assert!(new.exists());
    assert!(
        output.text.contains("nothing was replaced")
            && !output.text.contains("the rebuild replaced it"),
        "{}",
        output.text
    );
    assert_eq!(
        leftovers(&w)?,
        Vec::<String>::new(),
        "the unused rebuild went"
    );
    Ok(())
}

const CHILD: &str = "WRITFOLD_KB_PLACE_CHILD";
const STEP: &str = "WRITFOLD_KB_PLACE_STEP";
const STEPS: [&str; 4] = ["built", "named", "pointed", "unlinked"];

/// The child: one swap that aborts after a step. Does nothing unless the
/// parent set the environment.
#[test]
fn child() -> TestResult {
    let Ok(file) = std::env::var(CHILD) else {
        return Ok(());
    };
    let file = PathBuf::from(file);
    let place = Place::beside(&file).ok_or("an index file name")?;
    let temporary = rebuilt(&place, &file)?;
    let stop = std::env::var(STEP)?;
    place.put_probed(&temporary, Duration::from_millis(50), &|step| {
        if step == stop {
            std::process::abort();
        }
    })?;
    Ok(())
}

/// A swap killed after each of its steps: the next command answers from
/// an index that equals a rebuild, and the next build leaves one index
/// file and nothing else.
#[test]
fn a_swap_killed_at_any_step_leaves_an_index_that_answers() -> TestResult {
    for step in STEPS {
        let (w, file, _place) = built()?;
        let status_of_child = Command::new(std::env::current_exe()?)
            .args(["--exact", "child", "--nocapture", "--test-threads", "1"])
            .env(CHILD, &file)
            .env(STEP, step)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?;
        assert!(
            !status_of_child.success(),
            "the swap at {step} did not stop"
        );
        let pointed = matches!(step, "pointed" | "unlinked");
        assert_eq!(current(&w)? != file, pointed, "{step}: the pointer");
        assert!(current(&w)?.is_file(), "{step}: the pointer names a file");
        let (text, exit) = status(&w)?;
        assert_eq!(exit, 0, "{step}: {text}");
        assert!(text.contains("[fresh]"), "{step}: {text}");
        let (text, exit) = verify(&w)?;
        assert_eq!(exit, 0, "{step}: {text}");
        // The verify held the build lock, so it swept what the kill left.
        assert_eq!(leftovers(&w)?, Vec::<String>::new(), "{step}");
        assert_eq!(index_files(&w)?.len(), 1, "{step}");
    }
    Ok(())
}

/// Without the build lock (a file system that has none) two first builds
/// are not serial: no pointer, so no file whose lock to take. Each names
/// its own whole file; the pointer ends on one; the other stays whole for
/// whoever opened it, and a sweep removes it once nobody holds its lock.
#[test]
fn two_first_builds_without_the_build_lock_leave_a_pointer_and_a_whole_orphan() -> TestResult {
    for second_points_last in [true, false] {
        let (w, file, place) = built()?;
        let (one, two) = (rebuilt(&place, &file)?, rebuilt(&place, &file)?);
        std::fs::remove_file(pointer(&w)?)?;
        std::fs::remove_file(&file)?;
        let (first, second) = match second_points_last {
            true => {
                let first = place.install(None, &one)?;
                (first, place.install(None, &two)?)
            }
            false => {
                // The second names and points while the first has its
                // name and has not pointed yet.
                let second = std::cell::RefCell::new(None);
                let first = place.install_probed(None, &one, &|step| {
                    if step == "named" {
                        *second.borrow_mut() = Some(place.install(None, &two));
                    }
                })?;
                (first, second.into_inner().ok_or("the second ran")??)
            }
        };
        let (pointed, orphan) = match second_points_last {
            true => (&second, &first),
            false => (&first, &second),
        };
        assert_eq!(&current(&w)?, pointed);
        for whole in [&first, &second] {
            assert_eq!(integrity(&Connection::open(whole)?)?, "ok");
        }
        // A process that opened the orphan holds its write lock: kept.
        let user = mid_write(orphan)?;
        place.sweep();
        assert!(orphan.exists(), "a file somebody writes is not swept");
        user.execute_batch("ROLLBACK")?;
        drop(user);
        place.sweep();
        assert!(!orphan.exists() && pointed.exists());
        assert_eq!(index_files(&w)?.len(), 1);
        let (text, exit) = status(&w)?;
        assert_eq!(exit, 0, "{text}");
    }
    Ok(())
}

/// What a sweep takes: the temporaries of this design, and index files of
/// this build that no pointer names and nobody locks. It leaves the files
/// of versions before the pointer, and a build that is being put in place
/// (its builder holds its write lock from before it has its name).
#[test]
fn a_sweep_goes_by_locks_and_takes_no_file_that_has_an_owner() -> TestResult {
    let (w, file, place) = built()?;
    let d = dir(&w);
    let dead = d.join(".kb-tmp-rebuild-4194999-7.tmp");
    std::fs::write(&dead, "left by a killed build")?;
    let old_version = d.join(".kb-rebuild-4194999-7.tmp");
    std::fs::write(
        &old_version,
        "an older version's, perhaps alive in a sandbox",
    )?;
    let root = file.file_name().ok_or("name")?.to_string_lossy()[..21].to_owned();
    let fixed = d.join(format!("{root}.sqlite"));
    std::fs::copy(&file, &fixed)?;
    // A build in the middle of being put in place, seen by a sweep.
    let temporary = rebuilt(&place, &file)?;
    let seen = std::cell::Cell::new(false);
    let new = place.put_probed(&temporary, Duration::from_millis(50), &|step| {
        if step == "named" {
            let before = index_files(&w).unwrap_or_default();
            place.sweep();
            seen.set(index_files(&w).unwrap_or_default() == before && before.len() == 3);
        }
    })?;
    assert!(
        seen.get(),
        "the sweep took a file that was being put in place"
    );
    assert_eq!(current(&w)?, new);
    assert!(!dead.exists(), "a temporary of this design is swept");
    assert!(
        old_version.exists(),
        "an older version's temporary is left to it"
    );
    assert!(fixed.exists(), "an older version's index in use is left");
    Ok(())
}

/// One builder at a time: a command that needs a build waits for the
/// process that is building, then uses what that one built.
#[test]
fn a_second_builder_waits_and_uses_what_the_first_built() -> TestResult {
    let (w, file, place) = built()?;
    let Wait::Held(held) = lock::acquire(&place.build_lock(), "build", Duration::ZERO)? else {
        return Err("the build lock is free".into());
    };
    let temporary = rebuilt(&place, &file)?;
    std::fs::remove_file(pointer(&w)?)?;
    std::fs::remove_file(&file)?;
    let (text, exit, new) = std::thread::scope(|scope| -> TestResult<_> {
        let waiter = scope.spawn(|| status(&w).map_err(|e| e.to_string()));
        std::thread::sleep(Duration::from_millis(400));
        assert!(!waiter.is_finished(), "the command did not wait");
        assert_eq!(
            index_files(&w)?.len(),
            0,
            "the waiter built beside the builder"
        );
        let new = place.install(None, &temporary)?;
        drop(held);
        let (text, exit) = waiter.join().map_err(|_| "the waiter panicked")??;
        Ok((text, exit, new))
    })?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("[fresh]"), "{text}");
    assert_eq!(current(&w)?, new);
    assert_eq!(index_files(&w)?.len(), 1, "one build for two processes");
    Ok(())
}

const WAITER: &str = "WRITFOLD_KB_PLACE_WAITER";

/// The child of the next test: one command with a short wait.
#[test]
fn waiter() -> TestResult {
    let Ok(kb) = std::env::var(WAITER) else {
        return Ok(());
    };
    let request = writfold_kb::Request {
        verb: Verb::IndexStatus,
        kb: Some(PathBuf::from(&kb)),
        cwd: PathBuf::from(&kb),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(support::NOW),
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    };
    match writfold_kb::run(&request) {
        Ok(output) => println!("answered: {}", output.text),
        Err(error) => println!("error: {error}"),
    }
    Ok(())
}

/// Past the bound the command is refused and says who builds; a builder
/// that is killed leaves the lock free.
#[test]
fn a_wait_for_the_builder_is_bounded_and_names_it() -> TestResult {
    let (w, file, place) = built()?;
    std::fs::remove_file(pointer(&w)?)?;
    std::fs::remove_file(&file)?;
    let run = || -> TestResult<String> {
        let output = Command::new(std::env::current_exe()?)
            .args(["--exact", "waiter", "--nocapture", "--test-threads", "1"])
            .env(WAITER, &w.kb)
            .env("WRITFOLD_KB_BUILD_WAIT_MS", "150")
            .output()?;
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    };
    {
        let Wait::Held(_held) = lock::acquire(&place.build_lock(), "rebuild", Duration::ZERO)?
        else {
            return Err("the build lock is free".into());
        };
        let said = run()?;
        let me = format!("pid {} (rebuild, ", std::process::id());
        assert!(
            said.contains("error: refused: another process is building the index")
                && said.contains(&me)
                && said.contains("Run the command again"),
            "{said}"
        );
        assert_eq!(
            index_files(&w)?.len(),
            0,
            "the refused command built nothing"
        );
    }
    // The holder is gone (here: dropped; a kill closes the file as well).
    let said = run()?;
    assert!(
        said.contains("answered:") && said.contains("[rebuilt]"),
        "{said}"
    );
    assert_eq!(index_files(&w)?.len(), 1);
    Ok(())
}

/// A binary with another schema or extractor keeps an index of its own:
/// neither rebuilds what the other built.
#[test]
fn another_schema_or_extractor_has_a_pointer_of_its_own() -> TestResult {
    let (w, file, place) = built()?;
    let git_dir = w.kb.join(".git");
    let other = Place::named(&git_dir, "", "next-schema", "writfold-kb-extract/next")?;
    assert_ne!(other.pointer(), place.pointer());
    assert_eq!(
        other.build_lock(),
        place.build_lock(),
        "one builder per root"
    );
    assert_eq!(other.current(), None, "it has no index yet");
    // The other version builds its own and sweeps.
    let temporary = other.temporary("rebuild");
    std::fs::copy(&file, &temporary)?;
    let theirs = other.put(&temporary, Duration::from_millis(50))?;
    other.sweep();
    assert!(file.exists() && theirs.exists(), "each keeps its file");
    let (text, exit) = status(&w)?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("[fresh]"), "{text}");
    let name = theirs
        .file_name()
        .ok_or("name")?
        .to_string_lossy()
        .into_owned();
    assert!(text.contains(&format!("other-index: {name}")), "{text}");
    assert_eq!(place.current().as_deref(), Some(file.as_path()));
    Ok(())
}
