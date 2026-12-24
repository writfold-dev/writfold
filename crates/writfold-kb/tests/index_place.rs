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
use std::path::Path;
use std::time::Duration;
use support::TestResult;
use support::index::{
    built, current, dir, files, grow, index_files, integrity, journal, leftovers, mid_write,
    pointer, rebuilt, status, verify,
};
use writfold_kb::error::KbError;
use writfold_kb::index::place::Place;
use writfold_kb::{Verb, index};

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
    // The test's output names a generation as `<GEN>`.
    let stem = name.split('.').next().unwrap_or_default();
    assert!(
        text.contains(&format!("other-index: {stem}.<GEN>.sqlite")),
        "{text}"
    );
    assert_eq!(place.current().as_deref(), Some(file.as_path()));
    // Unused for more than seven days, the other version's index and its
    // pointer go at this version's next sweep.
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(8 * 24 * 3600);
    std::fs::File::options()
        .write(true)
        .open(&theirs)?
        .set_modified(long_ago)?;
    place.sweep();
    assert!(!theirs.exists() && !other.pointer().exists());
    assert!(file.exists() && place.pointer().exists());
    Ok(())
}

/// A rebuild that replaces the index while `index check` compares its copy:
/// the copy is of an index that is no longer the KB's, so the check claims
/// nothing about it, also when the copy holds a wrong row.
#[test]
fn a_rebuild_while_index_check_compares_claims_nothing() -> TestResult {
    let (w, before, _place) = built()?;
    let wrong = "UPDATE records SET title = 'planted' WHERE id = (SELECT min(id) FROM records)";
    assert_eq!(Connection::open(&before)?.execute(wrong, [])?, 1);
    let (text, exit) = w.run(&w.request(Verb::IndexCheck))?;
    assert_eq!(exit, 1, "{text}");
    assert!(text.contains("table records [differs]"), "{text}");
    let rebuild = || {
        let _ = w.run(&w.request(Verb::IndexRebuild));
    };
    let got = writfold_kb::index_check_with(&w.request(Verb::IndexCheck), &rebuild)?;
    assert_ne!(w.index()?, before, "nothing was rebuilt");
    assert!(
        got.text.contains("moved while it was compared") && !got.text.contains("[differs]"),
        "{}",
        got.text
    );
    let (text, _) = w.run(&w.request(Verb::IndexCheck))?;
    assert!(!text.contains("[differs]"), "{text}");
    Ok(())
}

/// A rebuild unlinks the index between `index check`'s read of the pointer
/// and its open of the file: the check says that the index moved, as a
/// verify does, and not that a file cannot be opened.
#[test]
fn an_index_check_whose_file_was_unlinked_says_that_it_moved() -> TestResult {
    let (w, file, _place) = built()?;
    let ws = writfold_kb::workspace::discover(None, &w.kb)?;
    let tool = writfold_kb::workspace::GitTool::locate()?;
    let git = tool.admit()?;
    let repo = ws.repo.as_ref().ok_or("no repository")?;
    let snapshot = index::observe(&ws, repo, &git)?;
    // The pointer still names the file: the moment after a rebuild's
    // unlink and before its pointer is seen cannot be held open, so the
    // file is taken away under the pointer.
    std::fs::remove_file(&file)?;
    let report = index::verify::derived::against_files(&ws, repo, &git, &file, &snapshot, &|| {})?;
    assert!(report.moved && report.tables.is_empty());
    Ok(())
}
