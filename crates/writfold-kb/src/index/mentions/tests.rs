use super::{apart, replace};
use crate::index::schema::ddl;
use crate::model::Reference;
use rusqlite::Connection;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The candidates of a file, one a line, from line 1.
fn file(tokens: &[&str]) -> Vec<(String, u32)> {
    (tokens.iter().zip(1..))
        .map(|(token, line)| ((*token).to_owned(), line))
        .collect()
}

/// Write `found` for the file at `row`: whether they differed, and the
/// rows SQLite changed for it.
fn write(
    conn: &mut Connection,
    row: i64,
    found: &[(String, u32)],
) -> rusqlite::Result<(bool, u64)> {
    let before = conn.total_changes();
    let tx = conn.transaction()?;
    let changed = replace(&tx, row, found)?;
    tx.commit()?;
    Ok((changed, conn.total_changes() - before))
}

fn stored(conn: &Connection, row: i64) -> rusqlite::Result<Vec<(String, u32)>> {
    conn.prepare("SELECT token, line FROM mentions WHERE file = ?1 ORDER BY line, token")?
        .query_map([row], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

#[test]
fn only_what_came_went_or_moved_is_written() -> TestResult {
    let mut conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(false))?;
    let first = file(&["HBR-1", "harbor-api", "ev:run-7", "0a1b2c3d"]);
    assert_eq!(write(&mut conn, 7, &first)?, (true, 4));
    assert_eq!(stored(&conn, 7)?, first);
    // The same again writes nothing and says so.
    assert_eq!(write(&mut conn, 7, &first)?, (false, 0));
    // A line appended: its token, and no other row.
    let longer = file(&["HBR-1", "harbor-api", "ev:run-7", "0a1b2c3d", "HBR-2"]);
    assert_eq!(write(&mut conn, 7, &longer)?, (true, 1));
    assert_eq!(stored(&conn, 7)?, longer);
    // A line put before the others: every candidate is one line further.
    let mut moved = file(&[
        "quay-9",
        "HBR-1",
        "harbor-api",
        "ev:run-7",
        "0a1b2c3d",
        "HBR-2",
    ]);
    assert_eq!(write(&mut conn, 7, &moved)?, (true, 6));
    assert_eq!(stored(&conn, 7)?, moved);
    // One goes; the others are where they were.
    moved.retain(|(token, _)| token != "harbor-api");
    assert_eq!(write(&mut conn, 7, &moved)?, (true, 1));
    assert_eq!(stored(&conn, 7)?, moved);
    // A token found twice is kept once, at its first line.
    let twice = [("HBR-1".to_owned(), 3), ("HBR-1".to_owned(), 9)];
    assert_eq!(write(&mut conn, 8, &twice)?, (true, 1));
    assert_eq!(stored(&conn, 8)?, vec![("HBR-1".to_owned(), 3)]);
    // Another file's candidates are its own.
    assert_eq!(stored(&conn, 7)?, moved);
    assert_eq!(write(&mut conn, 7, &[])?, (true, 5));
    assert!(stored(&conn, 7)?.is_empty());
    assert_eq!(stored(&conn, 8)?.len(), 1);
    assert_eq!(write(&mut conn, 7, &[])?, (false, 0));
    Ok(())
}

/// A file's candidates are read from the index on the file, and one
/// candidate is written by its key: no statement reads the whole table.
#[test]
fn a_file_is_read_through_its_index() -> TestResult {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(false))?;
    let sql = "SELECT token, line FROM mentions INDEXED BY mentions_file WHERE file = ?1";
    let plan: Vec<String> = conn
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?
        .query_map([1], |r| r.get(3))?
        .collect::<rusqlite::Result<_>>()?;
    let wanted = "SEARCH mentions USING COVERING INDEX mentions_file (file=?)";
    assert_eq!(plan, [wanted]);
    Ok(())
}

#[test]
fn the_candidates_are_the_references_a_scan_found() {
    let reference = |token: &str, origin: &'static str, line| Reference {
        line,
        src: "doc:a.md".into(),
        rel: "r".into(),
        token: token.into(),
        origin,
        status: String::new(),
        cite: None,
    };
    let all = vec![
        reference("HBR-1", "field", 2),
        reference("code:src/a.rs", "cite", 5),
        reference("HBR-1", "mention", 7),
        reference("0a1b2c3d", "mention", 8),
    ];
    let (authored, candidates) = apart(all);
    let origins: Vec<&str> = authored.iter().map(|r| r.origin).collect();
    assert_eq!(origins, ["field", "cite"]);
    assert_eq!(
        candidates,
        [("HBR-1".to_owned(), 7), ("0a1b2c3d".to_owned(), 8)]
    );
}
