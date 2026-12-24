use super::{Input, build, delete_file, insert_file, insert_structure};
use crate::index::busy::unusable;
use crate::index::schema;
use crate::layout::Kind;
use rusqlite::Connection;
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
    Ok(std::fs::read(path)?)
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
    for table in ["refs", "fts", "names"] {
        assert!(count(&whole, table)? > 0, "{table} is empty");
        assert_eq!(count(&bare, table)?, 0, "{table}");
    }
    Ok(())
}
