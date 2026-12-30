//! A fault planted in the live index is found (#1209): a wrong row in any
//! derived table, and damage to the full-text indexes that leaves their
//! stored text alone. For the latter, whatever FTS5's `integrity-check` of
//! the live table says is damaged, `index verify` says too.
#[path = "support/planted.rs"]
mod planted;
mod support;

use planted::{
    PARTIAL, check, clean, old_check_finds, open, other_trigrams, planted_world, verify,
};
use rusqlite::Connection;
use support::TestResult;
use writfold_kb::Verb;
use writfold_kb::index::schema::CANONICAL;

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
const PLANTERS: [Planter; 19] = [
    planter("files", "heading", "path"),
    planter("run_sidecars", "state", "path"),
    planter("provenance_records", "commit_sha", "path"),
    planter("provenance_hunks", "digest", "path"),
    planter("claims", "title", "path"),
    planter("claim_aliases", "source", "path"),
    planter("records", "title", "id"),
    planter("aliases", "source", "alias"),
    planter("dups", "id", "path"),
    planter("sections", "name", "path"),
    planter("forms", "form", "norm"),
    planter("heads", "path", "norm"),
    planter("words", "norm", "word"),
    planter("citations", "raw", "path"),
    planter("refs", "status", "path"),
    planter("mentions", "line", "token"),
    planter("edges", "status", "src"),
    planter("fts", "c3", "c4"),
    planter("names", "title", "path"),
];

/// The key of the first candidate of the first file that has one.
const FIRST_MENTION: &str = "(SELECT m.token, m.file FROM mentions m \
     JOIN names n ON n.row = m.file ORDER BY n.path, m.token LIMIT 1)";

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
        // The first row in the order the table is compared in, which for
        // `mentions` is not the order of its key.
        false if table == "mentions" => format!("(token, file) = {FIRST_MENTION}"),
        false => {
            let keys = keys.join(", ");
            format!("({keys}) = (SELECT {keys} FROM {table} ORDER BY {keys} LIMIT 1)")
        }
    };
    let from = match table.as_str() {
        "mentions" => format!("{table} WHERE {row}"),
        _ => format!("{table} LIMIT 1"),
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
            "INSERT INTO {table} SELECT {} FROM {from}",
            added.join(", ")
        ),
    ])
}

#[test]
fn a_wrong_row_in_each_table_is_found_and_replaced() -> TestResult {
    let (w, _file) = planted_world()?;
    clean(&w, "as built")?;
    let (text, exit) = check(&w)?;
    assert_eq!(exit, PARTIAL, "as built: {text}");
    assert!(!text.contains("[differs]"), "as built: {text}");
    let good = std::fs::read(w.index()?)?;
    for (table, select, keys) in CANONICAL {
        let p = PLANTERS
            .iter()
            .find(|p| p.table == table)
            .ok_or_else(|| format!("no planter for the table {table}"))?;
        for (n, sql) in plants(&open(&w.index()?)?, p)?.iter().enumerate() {
            let conn = open(&w.index()?)?;
            let before = first_key(&conn, select, keys)?;
            assert_eq!(conn.execute(sql, [])?, 1, "{table} {n}: {sql}");
            let key = std::cmp::min(before, first_key(&conn, select, keys)?);
            drop(conn);
            let (planted, at) = (std::fs::read(w.index()?)?, w.index()?);
            let (text, exit) = check(&w)?;
            assert_eq!(exit, 1, "check, {table} {n}: {text}");
            assert!(
                text.contains(&format!("table {table} [differs]"))
                    && text.contains(&format!("first-difference: {key}"))
                    && text.contains("next: writfold kb index verify"),
                "check, {table} {n}, {key}: {text}"
            );
            assert!(
                at == w.index()? && planted == std::fs::read(&at)?,
                "check replaces nothing"
            );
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
            std::fs::write(w.index()?, &good)?;
        }
    }
    Ok(())
}

/// `mentions` names a file by its row in `names`, and the tables are
/// compared by path. A candidate under a number that no file has is a
/// row without a path, which no rebuild has: it is found, whether the
/// candidate was left behind or the file's number was taken from under it.
#[test]
fn a_candidate_whose_number_no_file_has_is_found() -> TestResult {
    let (w, _file) = planted_world()?;
    clean(&w, "as built")?;
    let plants = [
        "INSERT INTO mentions VALUES ('left-behind-1', 999999, 1)",
        "UPDATE names SET row = 999998 WHERE row = (SELECT min(file) FROM mentions)",
    ];
    for sql in plants {
        let conn = open(&w.index()?)?;
        assert_eq!(conn.execute(sql, [])?, 1, "{sql}");
        drop(conn);
        let (text, exit) = check(&w)?;
        assert_eq!(exit, 1, "check, {sql}: {text}");
        assert!(text.contains("table mentions [differs]"), "{sql}: {text}");
        let (text, exit) = verify(&w)?;
        assert_eq!(exit, 1, "{sql}: {text}");
        assert!(
            text.contains("table mentions [differs]") && text.contains("the rebuild replaced it"),
            "{sql}: {text}"
        );
        clean(&w, "repaired")?;
    }
    Ok(())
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

#[test]
fn damage_to_the_entries_of_fts_alone_is_found() -> TestResult {
    let (w, _file) = planted_world()?;
    entries_only(&open(&w.index()?)?)?;
    assert!(old_check_finds(&w.index()?, "fts")?);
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
    let (w, _file) = planted_world()?;
    other_trigrams(&open(&w.index()?)?)?;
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
    let (w, _file) = planted_world()?;
    let uncounted =
        "files re-derived since are not counted (an older version refreshed this index)";
    let (text, _) = check(&w)?;
    assert!(text.contains("0 files re-derived since"), "{text}");
    // As its refresh leaves the notes: the pin moved, the count untouched.
    open(&w.index()?)?.execute("UPDATE meta SET value = 'older' WHERE key = 'pin'", [])?;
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
    let (w, _file) = planted_world()?;
    let writer = open(&w.index()?)?;
    writer.execute_batch("BEGIN IMMEDIATE")?;
    let got = clean(&w, "under a lock");
    writer.execute_batch("ROLLBACK")?;
    got?;
    Ok(())
}
