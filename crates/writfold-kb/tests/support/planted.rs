//! A KB with a row in every derived table, and what the tests of planted
//! faults ask of it.
use super::support::{TestResult, World, world};
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use writfold_kb::Verb;

pub const PARTIAL: u8 = 2;

/// A world whose KB gives every derived table a row and the trigram index
/// enough documents that one term has a doclist index at a small page size.
pub fn planted_world() -> TestResult<(World, PathBuf)> {
    let w = world(&[])?;
    let notes = w.kb.join("harbor/planted");
    std::fs::create_dir_all(&notes)?;
    for n in 0..600 {
        let text = format!("# Harbor note {n}\n\nharbor ledger Österreich 日本 w{n:05}\n");
        std::fs::write(notes.join(format!("note-{n:03}.md")), text)?;
    }
    // Further claims of one record ID, for `dups`.
    // Two of them, so that a deleted one leaves another.
    for year in ["ktlo/2024", "ktlo/2025"] {
        std::fs::create_dir_all(w.kb.join(year))?;
        std::fs::copy(
            w.kb.join("ktlo/2026/hbr-99-flush-stall.md"),
            w.kb.join(year).join("hbr-99-flush-stall.md"),
        )?;
    }
    // Two run sidecars, for `run_sidecars`, so that a deleted one leaves another.
    for run in ["runs/planted-01", "runs/planted-02"] {
        std::fs::create_dir_all(w.kb.join(run))?;
        std::fs::write(
            w.kb.join(run).join("writfold-run.json"),
            "{\"state\":\"done\"}\n",
        )?;
    }
    // Two commit-seal provenance records, for `provenance_records` and `provenance_hunks`.
    for (run, sha, digest) in [
        (
            "runs/planted-01/provenance",
            "1111111111111111111111111111111111111111",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ),
        (
            "runs/planted-02/provenance",
            "2222222222222222222222222222222222222222",
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        ),
    ] {
        let dir = w.kb.join(run);
        std::fs::create_dir_all(&dir)?;
        let body = format!(
            "{{\"schema\":\"writfold-provenance/1\",\"commit\":\"{sha}\",\"hunks\":[{{\"path\":\"src/lib.rs\",\"start_line\":1,\"end_line\":2,\"digest\":\"{digest}\",\"attribution\":\"attributed\",\"calls\":[{{\"session\":\"sess-1\",\"call\":1,\"agent\":\"main\"}}]}}]}}\n"
        );
        std::fs::write(dir.join(format!("{sha}.json")), body)?;
    }
    // The duplicate makes every answer partial, never failed.
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, PARTIAL, "{text}");
    // A repair puts a file of its own in place: `w.index()` after one.
    let file = w.index()?;
    Ok((w, file))
}

pub fn verify(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::IndexVerify))
}

/// A verify that found the index equal to the rebuild.
pub fn clean(w: &World, what: &str) -> TestResult<String> {
    let (text, exit) = verify(w)?;
    assert_eq!(exit, PARTIAL, "{what}: {text}");
    assert!(
        !text.contains("[differs]") && !text.contains("[failed]"),
        "{what}: {text}"
    );
    Ok(text)
}

pub fn check(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::IndexCheck))
}

pub fn open(file: &Path) -> TestResult<Connection> {
    let conn = Connection::open(file)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(conn)
}

/// FTS5's own check of the live table, undone: what `verify` used to run.
pub fn old_check_finds(file: &Path, table: &str) -> TestResult<bool> {
    let conn = open(file)?;
    conn.execute_batch("BEGIN")?;
    let found = conn
        .execute_batch(&format!(
            "INSERT INTO {table}({table}) VALUES ('integrity-check')"
        ))
        .is_err();
    conn.execute_batch("ROLLBACK")?;
    Ok(found)
}

/// The entries of one document of `tri`, made those of another text: its
/// stored text is the word table's and `names`', and stays.
pub fn other_trigrams(conn: &Connection) -> TestResult {
    let row: i64 = conn.query_row("SELECT row FROM names ORDER BY row LIMIT 1", [], |r| {
        r.get(0)
    })?;
    let (id, title, body): (String, Option<String>, String) = conn.query_row(
        "SELECT n.id, n.title, f.c3 FROM names n JOIN fts_content f ON f.id = n.row WHERE n.row = ?1",
        [row],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let title = title.unwrap_or_default();
    let had = writfold_kb::index::grams::words(&[&id, &title, &body]);
    conn.execute(
        "INSERT INTO tri(tri, rowid, grams) VALUES ('delete', ?1, ?2)",
        (row, had),
    )?;
    let grams = writfold_kb::index::grams::words(&["entirely other words"]);
    conn.execute(
        "INSERT INTO tri(rowid, grams) VALUES (?1, ?2)",
        (row, grams),
    )?;
    Ok(())
}
