//! `tri` (#1235): damage to it that leaves the stored text alone is found, a
//! refresh leaves it equal to a rebuild, and an index that does not answer
//! a substring fails the probes.
#[path = "support/planted.rs"]
mod planted;
mod support;

use planted::{check, clean, old_check_finds, open, other_trigrams, planted_world, verify};
use rusqlite::{Connection, OptionalExtension};
use std::path::Path;
use support::{TestResult, World};
use writfold_kb::Verb;
use writfold_kb::index::grams;
use writfold_kb::verbs::find::Filter;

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
        let grams = grams::words(&[&id, &title, &body]);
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
    let (w, _file) = planted_world()?;
    small_pages(&w.index()?)?;
    let text = clean(&w, "small pages are no difference")?;
    assert!(text.contains("check trigram-index [equal]"), "{text}");
    assert!(text.contains("check substring-probes [equal]"), "{text}");
    let good = std::fs::read(w.index()?)?;
    let mut faults = damage(&open(&w.index()?)?)?;
    faults.push(("other entries for one document", String::new()));
    let mut missed = Vec::new();
    for (name, sql) in faults {
        let conn = open(&w.index()?)?;
        match sql.is_empty() {
            true => other_trigrams(&conn)?,
            false if sql.contains(';') => conn.execute_batch(&sql)?,
            false => assert!(conn.execute(&sql, [])? > 0, "{name}: {sql}"),
        }
        drop(conn);
        let old = old_check_finds(&w.index()?, "tri")?;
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
        std::fs::write(w.index()?, &good)?;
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
    let (w, _file) = planted_world()?;
    open(&w.index()?)?.execute_batch("INSERT INTO tri(tri) VALUES ('delete-all')")?;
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
    let (w, _file) = planted_world()?;
    let notes = w.kb.join("harbor/planted");
    let only = "zqxjvkpw";
    std::fs::write(notes.join("note-001.md"), format!("# {only}\n"))?;
    std::fs::write(notes.join("note-002.md"), format!("# Two {only}\n"))?;
    // A NUL in a body: the words to remove are those of the whole text,
    // past where a search stops reading it.
    let nul = format!("# Nul\n\nbefore\0after {only}\n");
    std::fs::write(notes.join("note-005.md"), &nul)?;
    std::fs::write(notes.join("note-006.md"), &nul)?;
    check(&w)?;
    std::fs::write(notes.join("note-001.md"), "# Edited\n")?;
    std::fs::remove_file(notes.join("note-002.md"))?;
    std::fs::write(notes.join("note-005.md"), "# Nul\n\nbefore\0changed\n")?;
    std::fs::remove_file(notes.join("note-006.md"))?;
    check(&w)?;
    std::fs::write(notes.join("note-003.md"), "")?;
    std::fs::rename(notes.join("note-004.md"), notes.join("renamed.md"))?;
    check(&w)?;
    std::fs::write(notes.join("note-003.md"), "a\n")?;
    let (text, _) = check(&w)?;
    assert!(!text.contains("[differs]"), "{text}");
    let conn = open(&w.index()?)?;
    let count = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0));
    assert_eq!(
        count("SELECT count(*) FROM tri_docsize")?,
        count("SELECT count(*) FROM names")?
    );
    assert_eq!(
        count("SELECT count(*) FROM tri_docsize WHERE id NOT IN (SELECT row FROM names)")?,
        0
    );
    let gone = grams::expression(only).ok_or("no expression")?;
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

/// What a delete given one word too few leaves, planted on the file at
/// `name`: its rows gone, and that word still an entry of its rowid. The
/// file is then removed. Returns the rowid.
fn short_delete(w: &World, index: &Path, name: &str, left: &str) -> TestResult<i64> {
    let path = format!("harbor/planted/{name}");
    let conn = open(index)?;
    let (row, id, title, body): (i64, String, Option<String>, String) = conn.query_row(
        "SELECT n.row, n.id, n.title, f.c3 FROM names n JOIN fts_content f ON f.id = n.row \
         WHERE n.path = ?1",
        [&path],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let had = grams::words(&[&id, &title.unwrap_or_default(), &body]);
    let word = grams::words(&[left]);
    assert!(had.contains(&word), "{had}");
    conn.execute(
        "INSERT INTO tri(tri, rowid, grams) VALUES ('delete', ?1, ?2)",
        (row, had.replace(&word, "")),
    )?;
    conn.execute("DELETE FROM fts WHERE rowid = ?1", [row])?;
    conn.execute("DELETE FROM names WHERE row = ?1", [row])?;
    conn.execute("DELETE FROM files WHERE path = ?1", [&path])?;
    conn.execute("DELETE FROM sections WHERE path = ?1", [&path])?;
    std::fs::remove_file(w.kb.join(&path))?;
    Ok(row)
}

fn found(w: &World, text: &str) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::Find {
        text: text.into(),
        filter: Filter::default(),
        signatures: false,
    }))
}

/// A word left on a rowid no file has: verify says so, and a search that
/// meets it takes the index for damaged and rebuilds it.
#[test]
fn a_word_left_on_a_row_of_no_file_is_damage() -> TestResult {
    let (w, _file) = planted_world()?;
    std::fs::write(w.kb.join("harbor/planted/note-001.md"), "# One\n\nqzj\n")?;
    check(&w)?;
    short_delete(&w, &w.index()?, "note-001.md", "qzj")?;
    check(&w)?;
    // The verify replaces the index, so the damage is put back for the search.
    let good = std::fs::read(w.index()?)?;
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 1, "{text}");
    assert!(text.contains("check trigram-index [differs]"), "{text}");
    std::fs::write(w.index()?, &good)?;
    let (text, _) = found(&w, "qzj")?;
    assert!(text.contains("index=rebuilt"), "{text}");
    clean(&w, "rebuilt by the search")?;
    Ok(())
}

/// The same word on a rowid that another file then takes only names a
/// candidate, which its stored text rejects.
#[test]
fn a_word_left_on_a_row_used_again_is_rejected_by_the_text() -> TestResult {
    let (w, _file) = planted_world()?;
    std::fs::write(w.kb.join("harbor/planted/zz-last.md"), "# Last\n\nqzj\n")?;
    check(&w)?;
    let row = short_delete(&w, &w.index()?, "zz-last.md", "qzj")?;
    check(&w)?;
    std::fs::write(w.kb.join("harbor/planted/zz-next.md"), "# Next\n")?;
    check(&w)?;
    let reused: i64 = open(&w.index()?)?.query_row(
        "SELECT row FROM names WHERE path = 'harbor/planted/zz-next.md'",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(reused, row);
    let (text, _) = found(&w, "qzj")?;
    assert!(
        !text.contains("index=rebuilt") && !text.contains("zz-next"),
        "{text}"
    );
    let (text, exit) = verify(&w)?;
    assert_eq!(exit, 1, "{text}");
    assert!(text.contains("check trigram-index [differs]"), "{text}");
    Ok(())
}

/// Counted work (#1235, test 10): the pages of the index file a refresh
/// writes after one line is appended to one file.
#[test]
fn a_refresh_after_one_appended_line_writes_few_pages() -> TestResult {
    let (w, _file) = planted_world()?;
    let note = w.kb.join("harbor/planted/note-001.md");
    let before = std::fs::read(w.index()?)?;
    let mut text = std::fs::read_to_string(&note)?;
    text.push_str("one more line\n");
    std::fs::write(&note, text)?;
    let (answer, _) = w.run(&w.request(Verb::IndexStatus))?;
    assert!(answer.contains("index=refreshed:1"), "{answer}");
    let after = std::fs::read(w.index()?)?;
    let written = (after.chunks(4096).enumerate())
        .filter(|(n, page)| before.chunks(4096).nth(*n) != Some(*page))
        .count();
    let pages = after.len() / 4096;
    println!("written={written} of {pages}");
    assert!(written <= 48, "{written} of {pages}");
    Ok(())
}
