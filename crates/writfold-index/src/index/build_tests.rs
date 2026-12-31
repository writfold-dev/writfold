use super::{
    FILE_ROW, Input, build, delete_file, forget_file, insert_file, insert_structure, renew_file,
};
use crate::index::busy::unusable;
use crate::index::schema;
use crate::layout::Kind;
use rusqlite::{Connection, StatementStatus};
use std::path::Path;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn built(path: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let inputs = (0..300).map(|n| Input {
        path: format!("notes/{n:03}.md"),
        kind: Kind::Dossier,
        bytes: Ok(format!("# Note {n}\n\nharbor ledger Österreich 日本 w{n:05}\n").into_bytes()),
    });
    let mut conn = Connection::open(path)?;
    build(&mut conn, inputs, &[("pin", "p".into())], true)?;
    drop(conn);
    Ok(crate::files::bytes(path)?)
}

/// The order of a file's trigrams is a function of its text, so two builds
/// of one tree give the same file.
#[test]
fn two_builds_of_one_tree_give_the_same_bytes() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("build-twice")?;
    let first = built(&dir.path().join("one.sqlite"))?;
    assert_eq!(first, built(&dir.path().join("two.sqlite"))?);
    Ok(())
}

/// A file that was parsed has a row of `names`; without it its old words
/// cannot be removed, which is damage. A new path, or a file that was not
/// parsed, has none.
#[test]
fn a_parsed_file_without_its_row_of_names_is_damage() -> TestResult {
    let mut conn = Connection::open_in_memory()?;
    let files = [
        ("a.md", Ok(b"# A\n".to_vec())),
        ("b.md", Err("cannot be read".to_owned())),
    ];
    let inputs = files.map(|(path, bytes)| Input {
        path: path.into(),
        kind: Kind::Dossier,
        bytes,
    });
    build(&mut conn, inputs, &[], true)?;
    conn.execute_batch("DELETE FROM names")?;
    let tx = conn.transaction()?;
    for path in ["new.md", "b.md"] {
        delete_file(&tx, path)?;
    }
    let error = delete_file(&tx, "a.md").err().ok_or("removed quietly")?;
    assert!(unusable(&error), "{error}");
    Ok(())
}

/// What a hook's view derives of a file is what a build writes of it
/// into the tables the view covers, with neither references nor text.
#[test]
fn the_structure_of_a_file_is_its_rows_without_references_and_text() -> TestResult {
    let text = "---\nticket: GEN-1\ntitle: One\nassets: [harbor-api]\nstatus: todo\n---\n\n# GEN-1\n\n## Notes\n\nSee harbor-api, \u{27e6}cite kind=web url=https://example.invalid/a seen=2026-01-01T00:00Z ttl=30d\u{27e7}.\n";
    let asset = "{\"id\": \"gen-asset-1\", \"kind\": \"service\", \"name\": \"Gen 1\", \"aliases\": [\"gen-alias\"], \"projects\": [\"harbor\"]}\n";
    let inputs = || {
        let files = [
            ("inventory/assets/gen-asset-1.json", asset),
            ("ktlo/2026/gen-1-x.md", text),
        ];
        files.map(|(path, text)| Input {
            path: path.into(),
            kind: crate::layout::classify(path).unwrap_or(Kind::Dossier),
            bytes: Ok(text.as_bytes().to_vec()),
        })
    };
    let (mut whole, mut bare) = (Connection::open_in_memory()?, Connection::open_in_memory()?);
    whole.execute_batch(&schema::ddl(true))?;
    bare.execute_batch(&schema::ddl(false))?;
    let tx = whole.transaction()?;
    for input in inputs() {
        insert_file(&tx, input)?;
    }
    tx.commit()?;
    let tx = bare.transaction()?;
    for input in inputs() {
        insert_structure(&tx, input)?;
    }
    tx.commit()?;
    let count = |conn: &Connection, table: &str| {
        conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
            r.get::<_, i64>(0)
        })
    };
    let rows = |conn: &Connection, table: &str| -> rusqlite::Result<Vec<String>> {
        let mut read = conn.prepare(&format!("SELECT * FROM {table} ORDER BY 1, 2"))?;
        let width = read.column_count();
        let row = |r: &rusqlite::Row<'_>| {
            let cells: rusqlite::Result<Vec<rusqlite::types::Value>> =
                (0..width).map(|c| r.get(c)).collect();
            cells.map(|cells| format!("{cells:?}"))
        };
        read.query_map([], row)?.collect()
    };
    for table in ["files", "claims", "claim_aliases", "sections", "citations"] {
        assert!(count(&whole, table)? > 0, "{table} is empty");
        assert_eq!(rows(&whole, table)?, rows(&bare, table)?, "{table}");
    }
    for table in ["refs", "mentions", "heads", "fts", "names"] {
        assert!(count(&whole, table)? > 0, "{table} is empty");
        assert_eq!(count(&bare, table)?, 0, "{table}");
    }
    Ok(())
}

/// A file that is derived again keeps its row of `names`, and with it
/// the candidates that did not change; a file that is no input any more
/// leaves none behind.
#[test]
fn a_file_derived_again_keeps_its_number_and_its_candidates() -> TestResult {
    let note = |path: &str, text: &str| Input {
        path: path.into(),
        kind: Kind::Dossier,
        bytes: Ok(text.as_bytes().to_vec()),
    };
    let mut conn = Connection::open_in_memory()?;
    let first = "# A\n\nSee HBR-1 and harbor-api.\n";
    let inputs = [note("a.md", first), note("b.md", "# B\n\nOn quay-7.\n")];
    build(&mut conn, inputs, &[], true)?;
    let rows = |conn: &Connection| -> rusqlite::Result<Vec<(String, i64, String, u32)>> {
        conn.prepare(
            "SELECT n.path, n.row, m.token, m.line FROM names n JOIN mentions m ON m.file = n.row \
             ORDER BY n.path, m.token",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect()
    };
    let before = rows(&conn)?;
    assert_eq!(before.len(), 3, "{before:?}");
    let row_of_a = before[0].1;
    // Derived again with one more line: the same number, one row written.
    let changes = conn.total_changes();
    let tx = conn.transaction()?;
    let row = delete_file(&tx, "a.md")?;
    assert_eq!(row, Some(row_of_a));
    let longer = format!("{first}\nAnd HBR-2.\n");
    assert!(renew_file(&tx, note("a.md", &longer), row)?);
    let written: i64 = tx.query_row(
        "SELECT count(*) FROM mentions WHERE file = ?1 AND token = 'HBR-2'",
        [row_of_a],
        |r| r.get(0),
    )?;
    tx.commit()?;
    assert_eq!(written, 1);
    assert!(conn.total_changes() > changes);
    let after = rows(&conn)?;
    assert_eq!(after.len(), 4, "{after:?}");
    assert!(before.iter().all(|row| after.contains(row)), "{after:?}");
    // The same text again: nothing of its candidates differs.
    let tx = conn.transaction()?;
    let row = delete_file(&tx, "a.md")?;
    assert!(!renew_file(&tx, note("a.md", &longer), row)?);
    // No input any more: its candidates go with its number.
    let row = delete_file(&tx, "a.md")?;
    assert!(forget_file(&tx, "a.md", row)?);
    tx.commit()?;
    let left = rows(&conn)?;
    assert_eq!(left.len(), 1, "{left:?}");
    let orphans: i64 = conn.query_row(
        "SELECT count(*) FROM mentions WHERE file NOT IN (SELECT row FROM names)",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(orphans, 0);
    Ok(())
}

fn ticket(n: usize, more: &str) -> Input {
    let text = format!(
        "---\nticket: T-{n}\ntitle: Ticket {n}\nstatus: todo\n---\n\n# T-{n}\n\n## Notes\n\nSee HBR-{n}.{more}\n"
    );
    Input {
        path: format!("ktlo/2026/t-{n}.md"),
        kind: Kind::Ticket,
        bytes: Ok(text.into_bytes()),
    }
}

/// How often the statement that writes a file's row has run since it was
/// prepared: once for each file, when it was kept.
fn file_rows(conn: &Connection) -> rusqlite::Result<i32> {
    Ok(conn
        .prepare_cached(FILE_ROW)?
        .get_status(StatementStatus::Run))
}

/// A build and a refresh keep each of their statements for all files. A
/// record's file is written with more of them than a connection keeps
/// unless told, and then each was prepared again for each file.
#[test]
fn a_statement_is_prepared_once_for_all_files() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("build-statements")?;
    let file = dir.path().join("index.sqlite");
    let mut conn = Connection::open(&file)?;
    build(&mut conn, (0..5).map(|n| ticket(n, "")), &[], true)?;
    let records: i64 = conn.query_row("SELECT count(*) FROM records", [], |r| r.get(0))?;
    assert_eq!(records, 5);
    assert_eq!(file_rows(&conn)?, 5, "a build prepared it again");
    drop(conn);
    // As a refresh derives changed files, on a connection of its own.
    let mut conn = Connection::open(&file)?;
    let tx = conn.transaction()?;
    for n in 0..5 {
        let path = format!("ktlo/2026/t-{n}.md");
        let row = delete_file(&tx, &path)?;
        assert!(renew_file(&tx, ticket(n, " And HBR-9."), row)?);
    }
    tx.commit()?;
    assert_eq!(file_rows(&conn)?, 5, "a refresh prepared it again");
    Ok(())
}

/// A larger synthetic `runs/` batch past the parallel prep threshold (#945)
/// builds deterministically to identical SQLite bytes and answers both FTS5
/// word and trigram substring queries.
#[test]
fn parallel_pipeline_is_deterministic_and_searchable() -> TestResult {
    let make = || -> Vec<Input> {
        let mut out = vec![Input {
            path: "inventory/assets/synth-api.json".into(),
            kind: Kind::Asset,
            bytes: Ok(
                b"{\"id\":\"synth-api\",\"kind\":\"service\",\"name\":\"Synth API\"}\n".to_vec(),
            ),
        }];
        for i in 0..48 {
            let text = format!(
                "# Run note {i}\n\n## Summary\n\nSee synth-api and token-{i:03} for ledger flush.\n"
            );
            out.push(Input {
                path: format!("runs/run-{:02}/note-{i:03}.md", i / 12),
                kind: Kind::Doc,
                bytes: Ok(text.into_bytes()),
            });
        }
        out
    };
    let dir = writfold_runtime::testdir::Dir::new("parallel-945")?;
    let p1 = dir.path().join("one.sqlite");
    let p2 = dir.path().join("two.sqlite");
    for path in [&p1, &p2] {
        let mut conn = Connection::open(path)?;
        build(&mut conn, make(), &[("pin", "p".into())], true)?;
    }
    assert_eq!(crate::files::bytes(&p1)?, crate::files::bytes(&p2)?);
    let conn = Connection::open(&p1)?;
    let files: i64 = conn.query_row("SELECT count(*) FROM files", [], |r| r.get(0))?;
    assert_eq!(files, 49);
    let hits = crate::index::search::substring(&conn, "token-037", 5)?;
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path, "runs/run-03/note-037.md");
    Ok(())
}
