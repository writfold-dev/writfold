//! A refresh writes the rows of `refs` that differ (#1247): after edits in
//! which they move, repeat, swap places and disappear the index equals a
//! rebuild and answers as one, and a line appended to a file writes no page
//! of `refs` or its indexes.
mod support;

use rusqlite::Connection;
use std::collections::BTreeSet;
use std::path::PathBuf;
use support::{TestResult, World, world};
use writfold_kb::Verb;

const NOTE: &str = "harbor/notes/refs.md";

fn index(w: &World) -> TestResult<PathBuf> {
    let found = std::fs::read_dir(w.kb.join(".git/writfold"))?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "sqlite"));
    Ok(found.ok_or("no index")?)
}

fn run(w: &World, verb: Verb) -> TestResult<String> {
    Ok(w.run(&w.request(verb))?.0)
}

/// A read refreshes the one changed file in place.
fn refresh(w: &World, text: Option<&str>) -> TestResult {
    let note = w.kb.join(NOTE);
    match text {
        Some(text) => {
            std::fs::create_dir_all(note.parent().ok_or("parent")?)?;
            std::fs::write(note, text)?;
        }
        None => std::fs::remove_file(note)?,
    }
    let answer = run(w, Verb::IndexStatus)?;
    assert!(answer.contains("index=refreshed:1"), "{answer}");
    Ok(())
}

/// What the graph says of the records the note names, without the trailer.
fn answers(w: &World) -> TestResult<Vec<String>> {
    let mut found = Vec::new();
    for target in ["HBR-101", "HBR-99", "harbor-api"] {
        let uses = run(
            w,
            Verb::Uses {
                target: target.into(),
            },
        )?;
        let lines: Vec<&str> = uses.lines().filter(|l| !l.starts_with("# ")).collect();
        found.push(lines.join("\n"));
    }
    Ok(found)
}

#[test]
fn edits_that_move_rows_leave_the_index_of_a_rebuild() -> TestResult {
    let w = world(&[])?;
    run(&w, Verb::IndexStatus)?;
    let (a, b, c) = ("See HBR-101.", "After HBR-99.", "On harbor-api.");
    let edits: [(&str, Vec<&str>); 12] = [
        ("new", vec![a, b, c]),
        ("a line added at the end", vec![a, b, c, a]),
        ("a line added at the start", vec!["Intro.", a, b, c, a]),
        ("a line added in the middle", vec!["Intro.", a, c, b, c, a]),
        ("lines swapped", vec!["Intro.", c, a, b, c, a]),
        ("a line removed", vec!["Intro.", c, a, c, a]),
        ("a reference changed", vec!["Intro.", c, b, c, a]),
        ("repeated", vec![b, b, b, b]),
        ("fewer of them", vec![b]),
        ("emptied", vec![]),
        ("filled", vec![a, a, c]),
        ("replaced", vec!["Nothing here names anything.", "HBR-99"]),
    ];
    for (what, lines) in edits {
        let text = format!("# Refs\n\n{}\n", lines.join("\n\n"));
        refresh(&w, Some(&text))?;
        let refreshed = answers(&w)?;
        let verify = run(&w, Verb::IndexVerify)?;
        assert!(!verify.contains("[differs]"), "{what}: {verify}");
        run(&w, Verb::IndexRebuild)?;
        assert_eq!(refreshed, answers(&w)?, "{what}");
    }
    refresh(&w, None)?;
    let verify = run(&w, Verb::IndexVerify)?;
    assert!(!verify.contains("[differs]"), "removed: {verify}");
    Ok(())
}

/// The pages of `refs` and of `mentions`, and of their indexes.
fn pages_of_refs(conn: &Connection) -> rusqlite::Result<BTreeSet<usize>> {
    conn.prepare(
        "SELECT pageno FROM dbstat WHERE name IN \
         (SELECT name FROM sqlite_schema WHERE tbl_name IN ('refs', 'mentions'))",
    )?
    .query_map([], |r| r.get(0))?
    .collect()
}

/// Counted work: the pages a refresh writes after one appended line.
#[test]
fn an_appended_line_writes_no_page_of_refs() -> TestResult {
    let w = world(&[])?;
    let body: String = (0..3000)
        .map(|n| {
            format!(
                "Line {n} names HBR-{} and GEN-{n} on harbor-api.\n\n",
                1000 + n
            )
        })
        .collect();
    let text = format!("# Refs\n\n{body}");
    let note = w.kb.join(NOTE);
    std::fs::create_dir_all(note.parent().ok_or("parent")?)?;
    std::fs::write(&note, &text)?;
    run(&w, Verb::IndexStatus)?;
    let file = index(&w)?;
    let refs = pages_of_refs(&Connection::open(&file)?)?;
    assert!(refs.len() > 50, "{}", refs.len());
    let before = std::fs::read(&file)?;
    refresh(&w, Some(&format!("{text}One more line.\n")))?;
    let after = std::fs::read(&file)?;
    let written: Vec<usize> = (after.chunks(4096).enumerate())
        .filter(|(n, page)| before.chunks(4096).nth(*n) != Some(*page))
        .map(|(n, _)| n + 1)
        .collect();
    let of_refs = written.iter().filter(|page| refs.contains(page)).count();
    println!("written={} of_refs={of_refs}", written.len());
    assert_eq!(of_refs, 0, "{written:?}");
    // The text of the file is stored again; nothing else grows with it.
    assert!(written.len() <= 160, "{}", written.len());
    Ok(())
}
