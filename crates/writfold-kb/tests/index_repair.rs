//! `index verify` repairs only a confirmed mismatch at a still-current pin
//! (#58): a corrupted index is found at its first differing key (early and
//! late in a table) and replaced by the rebuild; when the KB is edited, or
//! another process commits to the live index, between the comparison and
//! the repair, nothing is replaced and nothing is claimed. A killed
//! verify's temporary file is swept.
mod support;

use rusqlite::Connection;
use std::path::{Path, PathBuf};
use support::{TestResult, World, world};
use writfold_kb::Verb;

/// The live index file of the world's KB: the one its pointer names. A
/// repair puts a file of its own in place, so it is read at each use.
fn index_file(w: &World) -> TestResult<PathBuf> {
    w.index()
}

fn built() -> TestResult<(World, PathBuf)> {
    let w = world(&[])?;
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{text}");
    let file = index_file(&w)?;
    Ok((w, file))
}

fn execute(file: &Path, sql: &str) -> TestResult {
    let conn = Connection::open(file)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch(sql)?;
    Ok(())
}

/// The file whose `files` row the tests corrupt: not one they edit.
const VICTIM: &str = "(SELECT min(path) FROM files WHERE path <> 'harbor/README.md')";

/// The corrupted marker of the victim's row, if still there.
fn marker(file: &Path) -> TestResult<String> {
    let conn = Connection::open(file)?;
    let sql = format!("SELECT coalesce(parse_error, '') FROM files WHERE path = {VICTIM}");
    Ok(conn.query_row(&sql, [], |r| r.get(0))?)
}

/// Corrupt a Phase A row of the live index (a refresh leaves it alone).
fn corrupt_first(file: &Path) -> TestResult {
    execute(
        file,
        &format!("UPDATE files SET parse_error = 'corrupt' WHERE path = {VICTIM}"),
    )
}

fn verify(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::IndexVerify))
}

fn verify_with(w: &World, between: &dyn Fn()) -> TestResult<(String, u8)> {
    let output = writfold_kb::index_verify_with(&w.request(Verb::IndexVerify), &|| {}, between)?;
    Ok((output.text, output.exit))
}

#[test]
fn a_corrupt_index_is_found_at_its_first_key_and_replaced() -> TestResult {
    let (w, file) = built()?;
    let sql = format!("SELECT path FROM files WHERE path = {VICTIM}");
    let first: String = Connection::open(index_file(&w)?)?.query_row(&sql, [], |r| r.get(0))?;
    corrupt_first(&file)?;
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 1, "{text}");
    assert!(
        text.contains(&format!("first-difference: {first}")),
        "early: {text}"
    );
    assert!(text.contains("the rebuild replaced it"), "{text}");
    assert_ne!(marker(&index_file(&w)?)?, "corrupt");
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "repaired: {text}");
    // The last edge in canonical order: found there, not earlier.
    let conn = Connection::open(index_file(&w)?)?;
    let key: (String, String, String, String, String, i64) = conn.query_row(
        "SELECT src, rel, dst, origin, prov_path, prov_line FROM edges ORDER BY src DESC, rel DESC, dst DESC, origin DESC, prov_path DESC, prov_line DESC LIMIT 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
    )?;
    drop(conn);
    let src = key.0.clone();
    let update = Connection::open(index_file(&w)?)?;
    update.execute(
        "UPDATE edges SET status = 'corrupt' WHERE src = ?1 AND rel = ?2 AND dst = ?3 AND origin = ?4 AND prov_path = ?5 AND prov_line = ?6",
        (&key.0, &key.1, &key.2, &key.3, &key.4, key.5),
    )?;
    drop(update);
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 1, "{text}");
    let row = text
        .lines()
        .find(|l| l.starts_with("table edges [differs]"))
        .ok_or("edges row")?;
    assert!(row.contains("differs"), "{text}");
    assert!(
        text.contains(&format!("first-difference: {src} ")),
        "late: {text}"
    );
    Ok(())
}

#[test]
fn an_edit_between_comparison_and_repair_replaces_nothing() -> TestResult {
    let (w, file) = built()?;
    corrupt_first(&file)?;
    let edited = w.kb.join("harbor/README.md");
    let between = || {
        let _ = std::fs::write(&edited, "# Harbor\n\nedited while verify ran\n");
    };
    let (text, exit) = verify_with(&w, &between)?;
    assert_eq!(exit, 2, "{text}");
    assert!(
        text.contains("moved while it was compared: nothing was replaced"),
        "{text}"
    );
    // No row reads as damage: the tree moved under the comparison.
    assert!(
        text.contains("[moved]") && !text.contains("[differs]"),
        "{text}"
    );
    assert_eq!(
        marker(&index_file(&w)?)?,
        "corrupt",
        "the index was left alone"
    );
    // Observed again, the corruption is still found and now repaired.
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 1, "{text}");
    assert_ne!(marker(&index_file(&w)?)?, "corrupt");
    Ok(())
}

#[test]
fn a_commit_to_the_live_index_between_comparison_and_repair_replaces_nothing() -> TestResult {
    let (w, file) = built()?;
    corrupt_first(&file)?;
    // Another process commits to the live index (a refresh, say); the
    // comparison's read transaction kept it out until the comparison ended.
    let between = || {
        let _ = execute(
            &file,
            "UPDATE records SET summary = 'written by another process' WHERE id = (SELECT max(id) FROM records)",
        );
    };
    let (text, exit) = verify_with(&w, &between)?;
    assert_eq!(exit, 2, "{text}");
    assert!(text.contains("nothing was replaced"), "{text}");
    assert_eq!(marker(&index_file(&w)?)?, "corrupt");
    Ok(())
}

/// Another writer keeps the lock the repair needs: nothing is replaced, and
/// the rebuild is not left beside the index.
#[test]
fn a_writer_that_keeps_the_index_stops_the_repair_and_leaves_no_file() -> TestResult {
    let (w, file) = built()?;
    corrupt_first(&file)?;
    let holder = std::cell::RefCell::new(None);
    let between = || {
        *holder.borrow_mut() = Connection::open(&file)
            .and_then(|c| c.execute_batch("BEGIN IMMEDIATE").map(|()| c))
            .ok();
    };
    let (text, exit) = verify_with(&w, &between)?;
    assert!(holder.borrow().is_some(), "the lock was taken");
    assert_eq!(exit, 2, "{text}");
    assert!(text.contains("nothing was replaced"), "{text}");
    drop(holder);
    assert_eq!(marker(&index_file(&w)?)?, "corrupt");
    let left = std::fs::read_dir(file.parent().ok_or("parent")?)?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .count();
    assert_eq!(left, 0, "no rebuild is left");
    Ok(())
}

/// The live index is locked only while it is copied: another process's
/// refresh commits while verify rebuilds and compares.
#[test]
fn a_refresh_commits_while_verify_compares() -> TestResult {
    let (w, file) = built()?;
    let edited = w.kb.join("harbor/README.md");
    let other = std::cell::RefCell::new(String::new());
    let meanwhile = || {
        let _ = std::fs::write(&edited, "# Harbor\n\nedited while verify ran\n");
        *other.borrow_mut() = match w.run(&w.request(Verb::IndexStatus)) {
            Ok((text, _)) => text,
            Err(error) => error.to_string(),
        };
    };
    let output = writfold_kb::index_verify_with(&w.request(Verb::IndexVerify), &meanwhile, &|| {})?;
    let other = other.into_inner();
    assert!(other.contains("index=refreshed:1"), "{other}");
    // The KB moved, so nothing is claimed about the index.
    assert_eq!(output.exit, 2, "{}", output.text);
    assert!(
        output.text.contains("nothing was replaced"),
        "{}",
        output.text
    );
    let left = std::fs::read_dir(file.parent().ok_or("parent")?)?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .count();
    assert_eq!(left, 0, "no copy is left");
    Ok(())
}

#[test]
fn a_dead_process_temporary_file_is_swept() -> TestResult {
    let (w, file) = built()?;
    let dir = file.parent().ok_or("parent")?;
    // Every temporary of this design is made under the build lock, which
    // the verify holds: what it finds is a dead process's, whatever its
    // process id looks like from here (#1226).
    let dead = dir.join(".kb-tmp-verify-4194999-0.tmp");
    let counted = dir.join(".kb-tmp-rebuild-4194999-7.tmp");
    let other = dir.join(".kb-verify-4194999.tmp");
    let odd = dir.join("notes.tmp");
    std::fs::write(&dead, "left by a killed verify")?;
    std::fs::write(&counted, "left by a killed rebuild")?;
    std::fs::write(&other, "an older version's: left to it")?;
    std::fs::write(&odd, "not ours")?;
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 0, "{text}");
    assert!(!dead.exists(), "a dead process's file is swept");
    assert!(!counted.exists(), "a dead process's counted file is swept");
    assert!(other.exists(), "an older version's temporary is left");
    assert!(odd.exists(), "a name that is not ours is left");
    Ok(())
}

/// Two rebuilds in one process, interleaved as two threads' `Session::open`
/// can interleave them (#281): each builds its file, then each puts it in
/// place. Neither finds its file gone.
#[test]
fn two_rebuilds_in_one_process_each_publish_their_own_file() -> TestResult {
    let (w, file) = built()?;
    let place = writfold_kb::index::place::Place::beside(&file).ok_or("an index file name")?;
    let snapshot = writfold_kb::index::Snapshot {
        pin: writfold_kb::index::Pin {
            head: None,
            dirty: 0,
            digest: "interleaved".into(),
        },
        dirty: Vec::new(),
    };
    let first = place.temporary("rebuild");
    writfold_kb::index::build_file(&first, std::iter::empty(), &snapshot)?;
    let second = place.temporary("rebuild");
    writfold_kb::index::build_file(&second, std::iter::empty(), &snapshot)?;
    let wait = std::time::Duration::from_millis(50);
    let one = place.put(&first, wait)?;
    let two = place.put(&second, wait)?;
    assert!(!first.exists() && !second.exists(), "both were moved");
    assert!(!one.exists() && two.exists(), "the first was replaced");
    assert_eq!(index_file(&w)?, two);
    let pin: String =
        Connection::open(&two)?
            .query_row("SELECT value FROM meta WHERE key = 'pin'", [], |r| r.get(0))?;
    assert_eq!(pin, "interleaved");
    Ok(())
}
