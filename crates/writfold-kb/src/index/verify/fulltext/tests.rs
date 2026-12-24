use super::{checked, copy_of, scratch, trigram};
use crate::index::build::Text;
use crate::index::grams;
use crate::index::schema::ddl;
use rusqlite::Connection;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// An index of two documents; `second` is what its second one's trigram
/// entries are made of, while its stored text stays the same.
fn index(second: &str) -> Result<Connection, Box<dyn std::error::Error>> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    for (path, body) in [("1.md", "the harbor ledger"), ("2.md", "batch retry")] {
        Text {
            id: "id",
            title: Some("t"),
            summary: None,
            body,
            path,
        }
        .insert(&conn, true)?;
    }
    conn.execute(
        "INSERT INTO tri(tri, rowid, grams) VALUES ('delete', 2, ?1)",
        [grams::words(&["id", "t", "batch retry"])],
    )?;
    conn.execute(
        "INSERT INTO tri(rowid, grams) VALUES (2, ?1)",
        [grams::words(&["id", "t", second])],
    )?;
    Ok(conn)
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
    let (ours, theirs) = (index("batch retry")?, index("batch retrz")?);
    let same = trigram(&ours, &index("batch retry")?)?;
    assert_eq!((same.documents, same.difference), (2, None));
    let found = trigram(&ours, &theirs)?;
    assert_eq!(found.difference.as_deref(), Some("2.md"));
    Ok(())
}

#[test]
fn a_full_disk_is_an_error_not_a_finding_or_a_pass() -> TestResult {
    let body = (0..4000).map(|n| format!("w{n} ")).collect::<String>();
    let dir = writfold_runtime::testdir::Dir::new("fulltext-full")?;
    let ours = copy_of(&index(&body)?, &dir.path().join("copy.sqlite"))?;
    let pages: i64 = ours.query_row("PRAGMA page_count", [], |r| r.get(0))?;
    ours.execute_batch(&format!("PRAGMA max_page_count = {pages}"))?;
    // The check is an `INSERT`; one that needs a page finds no room.
    let got = checked(&ours, "tri");
    assert!(
        got.as_ref()
            .map_or_else(|e| e.to_string().contains("full"), Option::is_none),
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
