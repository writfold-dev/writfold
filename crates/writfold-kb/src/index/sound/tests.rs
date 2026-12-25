//! Each way an index of SQLite can disagree with its table, in a file
//! `quick_check` passes; and that both sides of each comparison are read
//! as they are meant to be.
use super::{Index, agrees, listed, sound};
use crate::index::schema;
use rusqlite::Connection;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn every_index_of_the_schema_is_read_as_itself_beside_its_table() -> TestResult {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&schema::ddl(true))?;
    let indexes: Vec<Index> = listed(&conn)?.ok_or("an index this cannot read")?;
    let names: Vec<&str> = indexes.iter().map(|index| index.name.as_str()).collect();
    for wanted in ["mentions_file", "records_path", "edges_dst", "claims_id"] {
        assert!(names.contains(&wanted), "{names:?}");
    }
    for index in &indexes {
        assert!(agrees(&conn, index)?, "{}", index.name);
        let columns = index.columns.join(", ");
        let plan = format!(
            "EXPLAIN QUERY PLAN SELECT {columns} FROM \"{}\" INDEXED BY \"{}\"",
            index.table, index.name
        );
        let said: String = conn.query_row(&plan, [], |r| r.get(3))?;
        assert!(
            said.contains(&index.name) && said.contains("COVERING"),
            "{said}"
        );
    }
    Ok(())
}

/// Change the table of `t(a, b)` while SQLite does not know of its index.
fn behind_its_back(file: &std::path::Path, change: &str) -> TestResult {
    let held = Connection::open(file)?;
    let (sql, root): (String, i64) = held.query_row(
        "SELECT sql, rootpage FROM sqlite_master WHERE name = 'i'",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    held.execute_batch("PRAGMA writable_schema = ON; DELETE FROM sqlite_master WHERE name = 'i'")?;
    drop(held);
    Connection::open(file)?.execute_batch(change)?;
    let held = Connection::open(file)?;
    held.execute_batch("PRAGMA writable_schema = ON")?;
    held.execute(
        "INSERT INTO sqlite_master VALUES ('index', 'i', 't', ?1, ?2)",
        (root, sql),
    )?;
    Ok(())
}

#[test]
fn an_index_that_lacks_holds_or_changes_a_row_is_not_sound() -> TestResult {
    let dir = Dir::new("sound")?;
    let changes = [
        ("", true),
        ("UPDATE t SET b = 'z' WHERE a = 2", false),
        ("DELETE FROM t WHERE a = 2", false),
        ("INSERT INTO t VALUES (9, 'q')", false),
        // Two values swapped: the same values, on other rows.
        (
            "UPDATE t SET b = CASE a WHEN 1 THEN 'two' ELSE 'one' END WHERE a < 3",
            false,
        ),
    ];
    for (n, (change, whole)) in changes.into_iter().enumerate() {
        let file = dir.join(format!("{n}.sqlite"));
        Connection::open(&file)?.execute_batch(
            "CREATE TABLE t(a INTEGER PRIMARY KEY, b TEXT);
             CREATE INDEX i ON t(b);
             INSERT INTO t VALUES (1, 'one'), (2, 'two'), (3, NULL);",
        )?;
        behind_its_back(&file, change)?;
        assert_eq!(sound(&Connection::open(&file)?)?, whole, "{change}");
    }
    Ok(())
}

#[test]
fn a_unique_index_with_two_alike_is_not_sound() -> TestResult {
    let dir = Dir::new("sound-unique")?;
    let file = dir.join("u.sqlite");
    Connection::open(&file)?.execute_batch(
        "CREATE TABLE t(a INTEGER PRIMARY KEY, b TEXT);
         CREATE INDEX i ON t(b);
         INSERT INTO t VALUES (1, 'one'), (2, 'one');",
    )?;
    let held = Connection::open(&file)?;
    held.execute_batch(
        "PRAGMA writable_schema = ON;
         UPDATE sqlite_master SET sql = 'CREATE UNIQUE INDEX i ON t(b)' WHERE name = 'i'",
    )?;
    drop(held);
    assert!(!sound(&Connection::open(&file)?)?);
    Ok(())
}
