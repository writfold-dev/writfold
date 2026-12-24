//! A damaged index costs one rebuild and is said (#1223). Damage that the
//! first `meta` read does not see used to fail the command, and every
//! command after it, until somebody ran `index rebuild` by hand. Now a
//! reading verb rebuilds the index once, answers from it and says so.
mod support;

use rusqlite::Connection;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use support::{TestResult, World, world};
use writfold_kb::Verb;

/// The live index file of the world's KB.
fn index_file(w: &World) -> TestResult<PathBuf> {
    let dir = w.kb.join(".git/writfold");
    let found = std::fs::read_dir(&dir)?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            name.starts_with("kb-index-") && name.ends_with(".sqlite")
        });
    found.ok_or_else(|| format!("no index in {}", dir.display()).into())
}

/// Overwrite the root page of `table`'s tree: the `meta` rows still read,
/// and the first query of the table finds the file malformed.
fn damage(file: &Path, table: &str) -> TestResult {
    let (page, size): (u64, u64) = {
        let conn = Connection::open(file)?;
        let page = conn.query_row(
            "SELECT rootpage FROM sqlite_schema WHERE name = ?1",
            [table],
            |r| r.get(0),
        )?;
        (page, conn.query_row("PRAGMA page_size", [], |r| r.get(0))?)
    };
    let mut raw = std::fs::OpenOptions::new().write(true).open(file)?;
    raw.seek(SeekFrom::Start((page - 1) * size))?;
    raw.write_all(&vec![0xA5; usize::try_from(size)?])?;
    Ok(())
}

/// The rebuild temporaries beside the index (none after a clean run).
fn temporaries(file: &Path) -> TestResult<usize> {
    let dir = file.parent().ok_or("no directory")?;
    Ok(std::fs::read_dir(dir)?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .count())
}

#[test]
fn a_damaged_index_is_rebuilt_once_and_the_answer_says_so() -> TestResult {
    let w = world(&[])?;
    let (sound, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{sound}");
    let file = index_file(&w)?;
    damage(&file, "files")?;
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("[rebuilt]"), "{text}");
    assert!(
        text.contains("the stored index was damaged") && text.contains("has been rebuilt"),
        "{text}"
    );
    assert_eq!(temporaries(&file)?, 0, "the rebuild is in place");
    // The next command meets a sound index and says nothing of it.
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("[fresh]") && !text.contains("damaged"),
        "{text}"
    );
    let (text, exit) = w.run(&w.request(Verb::IndexVerify))?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}
