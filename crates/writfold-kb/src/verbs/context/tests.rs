//! The run paths read without a body against the statement they replaced.
use super::paths::mentioning;
use crate::index::busy::unusable;
use crate::index::schema::ddl;
use rusqlite::Connection;
use rusqlite::limits::Limit;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The statement `runs` used: it loads every matching file's whole row.
fn old(conn: &Connection, phrase: &str) -> rusqlite::Result<Vec<String>> {
    conn.prepare(
        "SELECT DISTINCT path FROM fts WHERE fts MATCH ?1 AND path LIKE 'runs/%' ORDER BY path",
    )?
    .query_map([phrase], |r| r.get(0))?
    .collect()
}

/// One file in the word table, with its path in `text_rows`.
fn file(conn: &Connection, path: &str, body: &str) -> TestResult {
    conn.execute(
        "INSERT INTO fts (id, title, summary, body, path) VALUES (?1, 'T', '', ?2, ?1)",
        (path, body),
    )?;
    conn.execute(
        "INSERT INTO text_rows VALUES (?1, last_insert_rowid())",
        [path],
    )?;
    Ok(())
}

/// Files under `runs/` in several directories and in an order that is not
/// the order of their paths, a directory written in capitals, paths that
/// only begin like `runs/`, and files elsewhere, each with some of the IDs.
fn kb() -> Result<Connection, Box<dyn std::error::Error>> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    let places = [
        "runs/run-b/notes.md",
        "decisions/dec-1.md",
        "runs/run-a/manifest.json",
        "Runs/run-c/notes.md",
        "runs-old/run-d/notes.md",
        "runsx.md",
        "runs/run-a/notes.md",
        "RUNS/run-e/log.md",
        "notes/runs/inner.md",
        "runs/run-b/deep/er/log.md",
    ];
    let ids = ["asset-017", "DEC-1", "harbor-api", "x\"y"];
    for (n, place) in places.iter().enumerate() {
        let held: Vec<&str> = ids
            .iter()
            .enumerate()
            .filter(|(i, _)| (n + i) % 3 != 0)
            .map(|(_, id)| *id)
            .collect();
        file(
            &conn,
            place,
            &format!("About {}.\nMore text.\n", held.join(" and ")),
        )?;
    }
    Ok(conn)
}

fn phrase(id: &str) -> String {
    format!("\"{}\"", id.replace('"', "\"\""))
}

#[test]
fn the_two_statements_give_the_paths_of_the_one() -> TestResult {
    let conn = kb()?;
    let mut some = 0;
    for id in [
        "asset-017",
        "DEC-1",
        "dec-1",
        "harbor-api",
        "harbor",
        "x\"y",
        "absent-9",
        "text",
    ] {
        let before = old(&conn, &phrase(id))?;
        assert_eq!(mentioning(&conn, &phrase(id))?, before, "{id}");
        some += before.len();
    }
    assert!(some > 12, "the fixture gives paths: {some}");
    // A directory in capitals is taken as `LIKE` took it.
    assert!(
        mentioning(&conn, &phrase("text"))?
            .iter()
            .any(|p| p.starts_with("RUNS/"))
    );
    Ok(())
}

/// The work, counted: no body is loaded. Each body here is longer than
/// this connection allows a value, so the old statement fails on it.
#[test]
fn no_body_is_loaded_to_learn_a_path() -> TestResult {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    let long = format!("asset-017 {}", "filler ".repeat(3000));
    for n in 0..40 {
        let place = match n % 4 {
            0 => format!("runs/run-{n}/notes.md"),
            _ => format!("notes/{n}.md"),
        };
        file(&conn, &place, &long)?;
    }
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 8000)?;
    assert!(old(&conn, &phrase("asset-017")).is_err());
    assert_eq!(mentioning(&conn, &phrase("asset-017"))?.len(), 10);
    Ok(())
}

/// A matched row whose path is lost is damage, which rebuilds the index,
/// and not a shorter answer; one path held twice is damage too.
#[test]
fn a_matched_row_without_its_path_is_damage() -> TestResult {
    for harm in [
        "DELETE FROM text_rows WHERE path = 'runs/run-a/notes.md'",
        "DELETE FROM text_rows WHERE path = 'decisions/dec-1.md'",
        "DELETE FROM text_rows",
        "INSERT INTO text_rows SELECT 'runs/zz/copy.md', row FROM text_rows WHERE path = 'runsx.md'",
    ] {
        let conn = kb()?;
        conn.execute_batch(harm)?;
        let error = mentioning(&conn, &phrase("text")).err().ok_or(harm)?;
        let crate::error::KbError::Sqlite(error) = error else {
            return Err(format!("{error:?}").into());
        };
        assert!(unusable(&error), "{harm}: {error}");
    }
    Ok(())
}

/// Nothing matched: nothing more is read, and a transaction the caller
/// holds is neither ended nor replaced.
#[test]
fn inside_a_transaction_none_is_begun_or_ended() -> TestResult {
    let conn = kb()?;
    assert!(mentioning(&conn, &phrase("absent-9"))?.is_empty());
    assert!(conn.is_autocommit());
    conn.execute_batch("BEGIN")?;
    assert!(!mentioning(&conn, &phrase("text"))?.is_empty());
    assert!(
        !conn.is_autocommit(),
        "the caller's transaction is still open"
    );
    conn.execute_batch("COMMIT")?;
    Ok(())
}
