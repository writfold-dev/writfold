use super::{copy_of, scratch, structure, trigram};
use crate::index::schema::ddl;
use rusqlite::Connection;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// An index of two documents; `second` is what its second one's trigram
/// entries are made of, while its stored text stays the same.
fn index(second: &str) -> Result<Connection, Box<dyn std::error::Error>> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    for (row, body) in [(1, "the harbor ledger"), (2, second)] {
        conn.execute(
            "INSERT INTO tri(rowid, id, title, body, path) VALUES (?1, 'id', 't', ?2, ?3)",
            (row, body, format!("{row}.md")),
        )?;
        conn.execute(
            "INSERT INTO text_rows VALUES (?1, ?2)",
            (format!("{row}.md"), row),
        )?;
    }
    conn.execute("UPDATE tri_content SET c2 = 'batch retry' WHERE id = 2", [])?;
    Ok(conn)
}

fn aside(name: &str) -> Result<Connection, Box<dyn std::error::Error>> {
    let dir = writfold_runtime::testdir::Dir::new(name)?;
    let path = dir.path().join("shape.sqlite");
    Ok(scratch(&path)?)
}

#[test]
fn a_scratch_database_is_unlinked_as_soon_as_it_is_open() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("fulltext-scratch")?;
    let path = dir.path().join("shape.sqlite");
    let conn = scratch(&path)?;
    assert!(!path.exists());
    conn.execute_batch("CREATE TABLE t(x); INSERT INTO t VALUES (1)")?;
    Ok(())
}

#[test]
fn entries_alone_differ() -> TestResult {
    let into = aside("fulltext-differ")?;
    let (ours, theirs) = (index("batch retry")?, index("batch retrz")?);
    let same = trigram(&ours, &index("batch retry")?, &into)?;
    assert_eq!((same.documents, same.difference), (2, None));
    let found = trigram(&ours, &theirs, &into)?;
    assert_eq!(found.difference.as_deref(), Some("2.md"));
    Ok(())
}

#[test]
fn a_full_disk_is_an_error_not_a_finding_or_a_pass() -> TestResult {
    let into = aside("fulltext-full")?;
    let body = (0..4000).map(|n| format!("w{n} ")).collect::<String>();
    let ours = index(&body)?;
    into.execute_batch("PRAGMA max_page_count = 8")?;
    let got = structure(&ours, &into, "tri");
    assert!(
        got.as_ref().is_err_and(|e| e.to_string().contains("full")),
        "{got:?}"
    );
    Ok(())
}

/// A copy that cannot be finished is an error, and leaves no file.
#[test]
fn a_copy_cut_short_is_an_error() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("fulltext-copy")?;
    let path = dir.path().join("copy.sqlite");
    let body = (0..4000).map(|n| format!("w{n} ")).collect::<String>();
    let whole = index(&body)?;
    assert!(copy_of(&whole, &path).is_ok());
    // The destination cannot grow past a few pages, as on a full disk.
    let mut into = scratch(&path)?;
    into.execute_batch("PRAGMA max_page_count = 4")?;
    let step = rusqlite::backup::Backup::new(&whole, &mut into)?.step(-1);
    assert!(step.is_err(), "{step:?}");
    assert!(!path.exists());
    Ok(())
}
