//! `tri` (#1235): damage to it that leaves the stored text alone is found, a
//! refresh leaves it equal to a rebuild, and an index that does not answer
//! a substring fails the probes.
#[path = "support/planted.rs"]
mod planted;
mod support;

use planted::{check, clean, old_check_finds, open, other_trigrams, planted_world, verify};
use rusqlite::{Connection, OptionalExtension};
use std::path::Path;
use support::TestResult;

/// The `rowid` of a `tri_data` row: a leaf page, or a doclist-index page.
fn page(conn: &Connection, doclist_index: i64) -> TestResult<i64> {
    let at = format!("FROM tri_data WHERE id > 10 AND ((id >> 36) & 1) = {doclist_index}");
    let found = conn
        .query_row(
            &format!("SELECT id {at} ORDER BY id LIMIT 1 OFFSET (SELECT count(*) / 2 {at})"),
            [],
            |r| r.get(0),
        )
        .optional()?;
    found.ok_or_else(|| format!("no page with doclist_index={doclist_index}").into())
}

fn page_sql(conn: &Connection, doclist_index: i64, change: &str) -> TestResult<String> {
    let id = page(conn, doclist_index)?;
    Ok(match change {
        "delete" => format!("DELETE FROM tri_data WHERE id = {id}"),
        "bytes" => format!(
            "UPDATE tri_data SET block = CAST(substr(block, 1, 6) || X'7F7F' || substr(block, 9) AS BLOB) WHERE id = {id}"
        ),
        other => format!("UPDATE tri_data SET block = {other} WHERE id = {id}"),
    })
}

/// A row of `tri_idx` in the middle.
const IDX: &str = "WHERE (segid, term) = (SELECT segid, term FROM tri_idx ORDER BY segid, term LIMIT 1 OFFSET (SELECT count(*) / 2 FROM tri_idx))";

/// Each damage to the trigram index that leaves its stored text alone.
fn damage(conn: &Connection) -> TestResult<Vec<(&'static str, String)>> {
    Ok(vec![
        ("idx row deleted", format!("DELETE FROM tri_idx {IDX}")),
        ("idx row repointed", format!("UPDATE tri_idx SET pgno = pgno + 2 {IDX}")),
        ("idx row renamed", format!("UPDATE tri_idx SET term = X'307A7A7A' {IDX}")),
        ("idx row added", "INSERT INTO tri_idx SELECT segid, term || X'00', pgno + 10 FROM tri_idx ORDER BY segid, term LIMIT 1 OFFSET 5".to_owned()),
        ("leaf deleted", page_sql(conn, 0, "delete")?),
        ("leaf bytes", page_sql(conn, 0, "bytes")?),
        ("leaf emptied", page_sql(conn, 0, "X'00000004'")?),
        ("doclist index deleted", page_sql(conn, 1, "delete")?),
        ("doclist index bytes", page_sql(conn, 1, "zeroblob(length(block))")?),
        ("structure record", "UPDATE tri_data SET block = CAST(substr(block, 1, 5) || X'7F' || substr(block, 7) AS BLOB) WHERE id = 10".to_owned()),
        ("averages record", "UPDATE tri_data SET block = X'01020304' WHERE id = 1".to_owned()),
        ("docsize changed", "UPDATE tri_docsize SET sz = zeroblob(length(sz)) WHERE id = 7".to_owned()),
        ("docsize deleted", "DELETE FROM tri_docsize WHERE id = 7".to_owned()),
        ("docsize added", "INSERT INTO tri_docsize VALUES (999999, X'010101')".to_owned()),
        ("config version", "UPDATE tri_config SET v = 99 WHERE k = 'version'".to_owned()),
        ("documents swapped", "UPDATE names SET row = -7 WHERE row = 7; UPDATE names SET row = 7 WHERE row = 8; UPDATE names SET row = 8 WHERE row = -7".to_owned()),
    ])
}

/// The live index with small pages, so that its trigram index has many
/// leaves, term-index rows and doclist indexes. Its entries are unchanged.
fn small_pages(file: &Path) -> TestResult {
    let mut conn = open(file)?;
    let tx = conn.transaction()?;
    tx.execute_batch(
        "INSERT INTO tri(tri, rank) VALUES ('pgsz', 32); INSERT INTO tri(tri) VALUES ('delete-all')",
    )?;
    let files: Vec<(i64, String, Option<String>, String)> = tx
        .prepare(
            "SELECT n.row, n.id, n.title, f.c3 FROM names n JOIN fts_content f ON f.id = n.row \
             ORDER BY n.row",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (row, id, title, body) in files {
        let title = title.unwrap_or_default();
        let grams = writfold_kb::index::grams::words(&[&id, &title, &body]);
        tx.execute(
            "INSERT INTO tri(rowid, grams) VALUES (?1, ?2)",
            (row, grams),
        )?;
    }
    tx.commit()?;
    conn.execute_batch("INSERT INTO tri(tri) VALUES ('optimize')")?;
    Ok(())
}

#[test]
fn damage_to_the_trigram_index_alone_is_found() -> TestResult {
    let (w, file) = planted_world()?;
    small_pages(&file)?;
    let text = clean(&w, "small pages are no difference")?;
    assert!(text.contains("check trigram-index [equal]"), "{text}");
    assert!(text.contains("check substring-probes [equal]"), "{text}");
    let good = std::fs::read(&file)?;
    let mut faults = damage(&open(&file)?)?;
    faults.push(("other entries for one document", String::new()));
    let mut missed = Vec::new();
    for (name, sql) in faults {
        let conn = open(&file)?;
        match sql.is_empty() {
            true => other_trigrams(&conn)?,
            false if sql.contains(';') => conn.execute_batch(&sql)?,
            false => assert!(conn.execute(&sql, [])? > 0, "{name}: {sql}"),
        }
        drop(conn);
        let old = old_check_finds(&file, "tri")?;
        let got = verify(&w);
        println!("{name}: old={old} new={got:?}");
        // A database too damaged to read is an error, then as before.
        let found = got.as_ref().map_or(true, |(_, exit)| *exit == 1);
        if !found {
            missed.push((name, old));
        } else if let Ok((text, _)) = &got {
            assert!(text.contains("the rebuild replaced it"), "{name}: {text}");
            clean(&w, &format!("{name}, repaired"))?;
        }
        std::fs::write(&file, &good)?;
    }
    assert!(
        missed.is_empty(),
        "(fault, found by the old check): {missed:?}"
    );
    Ok(())
}

/// An index that holds no trigrams answers no substring search, and verify
/// says so of the texts it asks, not only of the entries it compares.
#[test]
fn an_index_without_trigrams_fails_the_substring_probes() -> TestResult {
    let (w, file) = planted_world()?;
    open(&file)?.execute_batch("INSERT INTO tri(tri) VALUES ('delete-all')")?;
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 1, "{text}");
    assert!(text.contains("check substring-probes [differs]"), "{text}");
    let text = clean(&w, "repaired")?;
    assert!(text.contains("check substring-probes [equal]"), "{text}");
    Ok(())
}

/// A refresh leaves no row of `tri` or `names` for a file that was changed,
/// emptied, renamed or removed, and after several in a row the index equals
/// a rebuild, the totals of `tri` included.
#[test]
fn a_refresh_leaves_no_row_of_the_old_text() -> TestResult {
    let (w, file) = planted_world()?;
    let notes = w.kb.join("harbor/planted");
    let only = "zqxjvkpw";
    std::fs::write(notes.join("note-001.md"), format!("# {only}\n"))?;
    std::fs::write(notes.join("note-002.md"), format!("# Two {only}\n"))?;
    check(&w)?;
    std::fs::write(notes.join("note-001.md"), "# Edited\n")?;
    std::fs::remove_file(notes.join("note-002.md"))?;
    check(&w)?;
    std::fs::write(notes.join("note-003.md"), "")?;
    std::fs::rename(notes.join("note-004.md"), notes.join("renamed.md"))?;
    check(&w)?;
    std::fs::write(notes.join("note-003.md"), "a\n")?;
    let (text, _) = check(&w)?;
    assert!(!text.contains("[differs]"), "{text}");
    let conn = open(&file)?;
    let count = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0));
    assert_eq!(
        count("SELECT count(*) FROM tri_docsize")?,
        count("SELECT count(*) FROM names")?
    );
    assert_eq!(
        count("SELECT count(*) FROM tri_docsize WHERE id NOT IN (SELECT row FROM names)")?,
        0
    );
    let gone = writfold_kb::index::grams::expression(only).ok_or("no expression")?;
    let found: i64 =
        conn.query_row("SELECT count(*) FROM tri WHERE tri MATCH ?1", [gone], |r| {
            r.get(0)
        })?;
    assert_eq!(found, 0);
    drop(conn);
    let text = clean(&w, "after several refreshes")?;
    assert!(text.contains("check trigram-index [equal]"), "{text}");
    Ok(())
}
