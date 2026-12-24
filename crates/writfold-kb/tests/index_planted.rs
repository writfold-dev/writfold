//! A fault planted in the live index is found (#1209): a wrong row in any
//! derived table, and damage to the full-text indexes that leaves their
//! stored text alone. For the latter, whatever FTS5's `integrity-check` of
//! the live table says is damaged, `index verify` says too.
mod support;

use rusqlite::{Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::index::schema::CANONICAL;

const PARTIAL: u8 = 2;

/// A world whose KB gives every derived table a row and the trigram index
/// enough documents that one term has a doclist index at a small page size.
fn planted_world() -> TestResult<(World, PathBuf)> {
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
    // The duplicate makes every answer partial, never failed.
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, PARTIAL, "{text}");
    let file = std::fs::read_dir(w.kb.join(".git/writfold"))?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "sqlite"))
        .ok_or("no index")?;
    Ok((w, file))
}

fn verify(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::IndexVerify))
}

/// A verify that found the index equal to the rebuild.
fn clean(w: &World, what: &str) -> TestResult<String> {
    let (text, exit) = verify(w)?;
    assert_eq!(exit, PARTIAL, "{what}: {text}");
    assert!(
        !text.contains("[differs]") && !text.contains("[failed]"),
        "{what}: {text}"
    );
    Ok(text)
}

fn check(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::IndexCheck))
}

fn open(file: &Path) -> TestResult<Connection> {
    let conn = Connection::open(file)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(conn)
}

/// The key of the first row of a canonical select, as a report names it.
fn first_key(conn: &Connection, select: &str, keys: usize) -> TestResult<String> {
    let statement = conn.prepare(select)?;
    let columns = statement.column_names()[..keys].join(" || ' ' || ");
    let sql = format!("SELECT {columns} FROM ({select}) LIMIT 1");
    Ok(conn.query_row(&sql, [], |r| r.get(0))?)
}

/// How to plant into one table: the column whose value a change overwrites,
/// and the column an added row is given a key of its own in.
struct Planter {
    table: &'static str,
    change: &'static str,
    added: &'static str,
}

const fn planter(table: &'static str, change: &'static str, added: &'static str) -> Planter {
    Planter {
        table,
        change,
        added,
    }
}

/// One per table of [`CANONICAL`]; a full-text table is planted in its
/// stored text.
const PLANTERS: [Planter; 12] = [
    planter("files", "heading", "path"),
    planter("claims", "title", "path"),
    planter("claim_aliases", "source", "path"),
    planter("records", "title", "id"),
    planter("aliases", "source", "alias"),
    planter("dups", "id", "path"),
    planter("sections", "name", "path"),
    planter("citations", "raw", "path"),
    planter("refs", "status", "path"),
    planter("edges", "status", "src"),
    planter("fts", "c3", "c4"),
    planter("names", "title", "path"),
];

/// The statements that change one value, delete one row and add one row.
fn plants(conn: &Connection, p: &Planter) -> TestResult<[String; 3]> {
    let full_text = p.table == "fts";
    let table = match full_text {
        true => format!("{}_content", p.table),
        false => p.table.to_owned(),
    };
    let mut columns = Vec::new();
    let mut keys = Vec::new();
    let mut statement = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        columns.push(row.get::<_, String>(1)?);
        if row.get::<_, i64>(5)? > 0 {
            keys.push(row.get::<_, String>(1)?);
        }
    }
    let row = match full_text {
        true => format!(
            "id = (SELECT rowid FROM {} ORDER BY path, id LIMIT 1)",
            p.table
        ),
        false => {
            let keys = keys.join(", ");
            format!("({keys}) = (SELECT {keys} FROM {table} ORDER BY {keys} LIMIT 1)")
        }
    };
    let added: Vec<String> = columns
        .iter()
        .map(|c| match c {
            c if full_text && c == "id" => "999999".to_owned(),
            c if p.table == "names" && c == "row" => "999999".to_owned(),
            c if c == p.added => "'!planted'".to_owned(),
            c => c.clone(),
        })
        .collect();
    Ok([
        format!("UPDATE {table} SET {} = '~planted' WHERE {row}", p.change),
        format!("DELETE FROM {table} WHERE {row}"),
        format!(
            "INSERT INTO {table} SELECT {} FROM {table} LIMIT 1",
            added.join(", ")
        ),
    ])
}

#[test]
fn a_wrong_row_in_each_table_is_found_and_replaced() -> TestResult {
    let (w, file) = planted_world()?;
    clean(&w, "as built")?;
    let (text, exit) = check(&w)?;
    assert_eq!(exit, PARTIAL, "as built: {text}");
    assert!(!text.contains("[differs]"), "as built: {text}");
    let good = std::fs::read(&file)?;
    for (table, select, keys) in CANONICAL {
        let p = PLANTERS
            .iter()
            .find(|p| p.table == table)
            .ok_or_else(|| format!("no planter for the table {table}"))?;
        for (n, sql) in plants(&open(&file)?, p)?.iter().enumerate() {
            let conn = open(&file)?;
            let before = first_key(&conn, select, keys)?;
            assert_eq!(conn.execute(sql, [])?, 1, "{table} {n}: {sql}");
            let key = std::cmp::min(before, first_key(&conn, select, keys)?);
            drop(conn);
            let planted = std::fs::read(&file)?;
            let (text, exit) = check(&w)?;
            assert_eq!(exit, 1, "check, {table} {n}: {text}");
            assert!(
                text.contains(&format!("table {table} [differs]"))
                    && text.contains(&format!("first-difference: {key}"))
                    && text.contains("next: writfold kb index verify"),
                "check, {table} {n}, {key}: {text}"
            );
            assert!(planted == std::fs::read(&file)?, "check replaces nothing");
            let (text, exit) = verify(&w)?;
            assert_eq!(exit, 1, "{table} {n}: {text}");
            assert!(
                text.contains(&format!("table {table} [differs]")),
                "{table} {n}: {text}"
            );
            assert!(
                text.contains(&format!("first-difference: {key}")),
                "{table} {n}, {key}: {text}"
            );
            assert!(text.contains("the rebuild replaced it"), "{text}");
            clean(&w, &format!("{table} {n}, repaired"))?;
            std::fs::write(&file, &good)?;
        }
    }
    Ok(())
}

/// FTS5's own check of the live table, undone: what `verify` used to run.
fn old_check_finds(file: &Path, table: &str) -> TestResult<bool> {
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

/// Change what `fts` says of its first document and put its stored text
/// back.
fn entries_only(conn: &Connection) -> TestResult {
    let at = "FROM fts_content ORDER BY id LIMIT 1";
    let (row, text): (i64, String) = conn.query_row(&format!("SELECT id, c3 {at}"), [], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    conn.execute(
        "UPDATE fts SET body = 'entirely other words' WHERE rowid = ?1",
        [row],
    )?;
    conn.execute("UPDATE fts_content SET c3 = ?1 WHERE id = ?2", (text, row))?;
    Ok(())
}

/// The entries of one document of `tri`, made those of another text: its
/// stored text is the word table's and `names`', and stays.
fn other_trigrams(conn: &Connection) -> TestResult {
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

#[test]
fn damage_to_the_entries_of_fts_alone_is_found() -> TestResult {
    let (w, file) = planted_world()?;
    entries_only(&open(&file)?)?;
    assert!(old_check_finds(&file, "fts")?);
    for got in [check(&w)?, verify(&w)?] {
        let (text, exit) = got;
        assert_eq!(exit, 1, "{text}");
        assert!(text.contains("check fts-integrity [failed]"), "{text}");
    }
    clean(&w, "repaired")?;
    Ok(())
}

/// What `index check` does not look at it says it skipped: a fault there
/// does not fail it, and no row calls the trigram index clean.
#[test]
fn the_trigram_entries_are_skipped_by_index_check_and_said_so() -> TestResult {
    let (w, file) = planted_world()?;
    other_trigrams(&open(&file)?)?;
    let (text, exit) = check(&w)?;
    assert_eq!(exit, PARTIAL, "the duplicate's, as when clean: {text}");
    assert!(!text.contains("[differs]"), "{text}");
    assert!(text.contains("check trigram-index [skipped]"), "{text}");
    assert!(text.contains("last equal to a rebuild at kb="), "{text}");
    assert!(text.contains("0 files re-derived since"), "{text}");
    assert!(text.contains("next: writfold kb index verify"), "{text}");
    std::fs::write(w.kb.join("harbor/planted/note-001.md"), "# Edited\n")?;
    let (text, _) = check(&w)?;
    assert!(text.contains("1 files re-derived since"), "{text}");
    // Verify finds it, and its repair starts the count again.
    assert_eq!(verify(&w)?.1, 1);
    let (text, _) = check(&w)?;
    assert!(text.contains("0 files re-derived since"), "{text}");
    Ok(())
}

/// A verify that finds the index equal starts the count again.
#[test]
fn an_equal_verify_is_noted_for_index_check() -> TestResult {
    let (w, _file) = planted_world()?;
    std::fs::write(w.kb.join("harbor/planted/note-001.md"), "# Edited\n")?;
    let (text, _) = check(&w)?;
    assert!(text.contains("1 files re-derived since"), "{text}");
    clean(&w, "after an edit")?;
    let (text, _) = check(&w)?;
    assert!(text.contains("0 files re-derived since"), "{text}");
    Ok(())
}

/// An older version refreshes the same index and does not know the count.
/// Once one has, the count is not told until a verify or a build.
#[test]
fn a_count_an_older_version_passed_is_not_told() -> TestResult {
    let (w, file) = planted_world()?;
    let uncounted =
        "files re-derived since are not counted (an older version refreshed this index)";
    let (text, _) = check(&w)?;
    assert!(text.contains("0 files re-derived since"), "{text}");
    // As its refresh leaves the notes: the pin moved, the count untouched.
    open(&file)?.execute("UPDATE meta SET value = 'older' WHERE key = 'pin'", [])?;
    let (text, _) = check(&w)?;
    assert!(text.contains("last equal to a rebuild at kb="), "{text}");
    assert!(text.contains(uncounted), "{text}");
    assert!(!text.contains("0 files re-derived since"), "{text}");
    std::fs::write(w.kb.join("harbor/planted/note-001.md"), "# Edited\n")?;
    let (text, _) = check(&w)?;
    assert!(text.contains(uncounted), "{text}");
    clean(&w, "after an older refresh")?;
    let (text, _) = check(&w)?;
    assert!(text.contains("0 files re-derived since"), "{text}");
    Ok(())
}

#[test]
fn an_edit_while_index_check_compares_claims_nothing() -> TestResult {
    let (w, _file) = planted_world()?;
    let edited = w.kb.join("harbor/planted/note-002.md");
    let other = std::cell::RefCell::new(String::new());
    let edit = || {
        let _ = std::fs::write(&edited, "# Edited while check ran\n");
        // The index is not locked meanwhile: another process refreshes it.
        *other.borrow_mut() = match w.run(&w.request(Verb::IndexStatus)) {
            Ok((text, _)) => text,
            Err(error) => error.to_string(),
        };
    };
    let got = writfold_kb::index_check_with(&w.request(Verb::IndexCheck), &edit)?;
    let other = other.into_inner();
    assert!(other.contains("index=refreshed:1"), "{other}");
    assert_eq!(got.exit, PARTIAL, "{}", got.text);
    assert!(
        got.text.contains("moved while it was compared") && !got.text.contains("[differs]"),
        "{}",
        got.text
    );
    Ok(())
}

/// A verify of an index that equals the rebuild writes nothing to it, so it
/// does not need the write lock another process holds.
#[test]
fn a_verify_reads_the_live_index_under_another_writers_lock() -> TestResult {
    let (w, file) = planted_world()?;
    let writer = open(&file)?;
    writer.execute_batch("BEGIN IMMEDIATE")?;
    let got = clean(&w, "under a lock");
    writer.execute_batch("ROLLBACK")?;
    got?;
    Ok(())
}
