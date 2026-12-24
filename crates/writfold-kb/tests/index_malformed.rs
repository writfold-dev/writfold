//! A damaged index costs one rebuild and is said (#1223). Damage that the
//! first `meta` read does not see used to fail the command, and every
//! command after it, until somebody ran `index rebuild` by hand. Now a
//! verb that only reads rebuilds the index once, answers from it and says
//! so; a verb that may have written is refused once; and an error that
//! only looks like damage rebuilds nothing.
mod support;

use rusqlite::Connection;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use support::{TestResult, world};
use writfold_kb::Verb;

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
    let file = w.index()?;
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

/// A value of another type than the column is read as is an error of the
/// same kind as damage, and may be a mistake of ours. SQLite finds the
/// file sound, so nothing is rebuilt: or every command would pay a full
/// rebuild for ever.
#[test]
fn an_error_that_only_looks_like_damage_rebuilds_nothing() -> TestResult {
    let w = world(&[])?;
    let (sound, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{sound}");
    let file = w.index()?;
    Connection::open(&file)?.execute_batch("UPDATE records SET kind = x'ff'")?;
    for _ in 0..2 {
        let said = match writfold_kb::run(&w.request(Verb::IndexStatus)) {
            Ok(output) => return Err(format!("answered: {}", output.text).into()),
            Err(error) => error.to_string(),
        };
        assert!(
            said.contains("Invalid column type") && said.contains("it was not rebuilt"),
            "{said}"
        );
        assert_eq!(w.index()?, file, "the index was rebuilt");
    }
    Ok(())
}

/// `kb check` only reads: it is answered on the rebuilt index.
#[test]
fn a_check_on_a_damaged_index_is_answered() -> TestResult {
    let w = world(&[])?;
    let (sound, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{sound}");
    let file = w.index()?;
    damage(&file, "files")?;
    let output = writfold_kb::run(&w.request(Verb::Check { scope: None }))?;
    assert!(output.text.contains("check"), "{}", output.text);
    assert_ne!(w.index()?, file, "the damaged index was replaced");
    let (text, exit) = w.run(&w.request(Verb::IndexVerify))?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

/// A verb that writes may have done part of its work: the index is
/// rebuilt and the verb refused once, and it goes through when run again.
#[test]
fn a_writing_verb_on_a_damaged_index_is_refused_once() -> TestResult {
    use writfold_kb::write::Write;
    use writfold_kb::write::record::Ticket;
    let w = world(&[])?;
    let (sound, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{sound}");
    let file = w.index()?;
    damage(&file, "records")?;
    let ticket = || {
        Verb::Write(Write::Ticket(Ticket {
            ticket: "HBR-120".into(),
            title: "A ticket".into(),
            assets: vec!["harbor-api".into()],
            ..Ticket::default()
        }))
    };
    let refused = match writfold_kb::run(&w.request(ticket())) {
        Ok(output) => return Err(format!("answered: {}", output.text).into()),
        Err(error) => error.to_string(),
    };
    assert!(
        refused.contains("has been rebuilt") && refused.contains("run it again"),
        "{refused}"
    );
    assert_ne!(w.index()?, file, "the damaged index was replaced");
    let (text, exit) = w.run(&w.request(ticket()))?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

/// For `index verify` the damage is the finding: it fails, as it does on
/// a difference, and the index is rebuilt.
#[test]
fn a_verify_of_a_damaged_index_fails_and_leaves_a_rebuilt_one() -> TestResult {
    let w = world(&[])?;
    let (sound, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{sound}");
    let file = w.index()?;
    damage(&file, "files")?;
    let said = match writfold_kb::run(&w.request(Verb::IndexVerify)) {
        Ok(output) => return Err(format!("answered: {}", output.text).into()),
        Err(error) => error.to_string(),
    };
    assert!(
        said.contains("the stored index was damaged") && said.contains("has been rebuilt"),
        "{said}"
    );
    assert_ne!(w.index()?, file);
    let (text, exit) = w.run(&w.request(Verb::IndexVerify))?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}
