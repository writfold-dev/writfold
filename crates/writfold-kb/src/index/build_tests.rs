use super::{Input, build, delete_file};
use crate::index::busy::unusable;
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
