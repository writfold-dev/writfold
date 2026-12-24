//! The reads by rowid against the statements they replaced (#1231).
use super::super::{Hit, Near, closest, ranked, tolerance, typo};
use crate::index::busy::unusable;
use crate::index::query::{match_expression, nearest};
use crate::index::schema::ddl;
use rusqlite::Connection;
use rusqlite::limits::Limit;

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Row = (String, Option<String>, String);

const LIMITS: [usize; 4] = [1, 3, 10, 50];
const KINDS: [&[&str]; 4] = [
    &[],
    &["decision"],
    &["investigation", "ticket"],
    &["runbook"],
];

/// One file in both text tables, and its record when `kind` names one.
fn file(
    conn: &Connection,
    id: &str,
    path: &str,
    title: Option<&str>,
    body: &str,
    kind: Option<&str>,
) -> TestResult {
    conn.execute(
        "INSERT INTO fts (id, title, summary, body, path) VALUES (?1, ?2, '', ?3, ?4)",
        (id, title, body, path),
    )?;
    conn.execute(
        "INSERT INTO tri (rowid, id, title, body, path) VALUES (last_insert_rowid(), ?1, ?2, ?3, ?4)",
        (id, title, body, path),
    )?;
    if let Some(kind) = kind {
        conn.execute(
            "INSERT OR IGNORE INTO records VALUES (?1, ?2, ?3, 1, ?4, NULL, NULL, NULL, NULL, NULL, '{}')",
            (id, kind, path, title),
        )?;
    }
    Ok(())
}

/// Files of the same words, so most scores are equal; IDs that differ only
/// in case, one ID claimed by two files, records of several kinds, files of
/// none and untitled ones.
fn kb() -> Result<Connection, Box<dyn std::error::Error>> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    let words = ["ledger", "harbor", "quartz"];
    let kinds = [
        Some("decision"),
        Some("ticket"),
        Some("investigation"),
        None,
    ];
    for n in (0..240_usize).rev() {
        let word = words.get(n % words.len()).copied().unwrap_or_default();
        let kind = kinds.get(n / 3 % kinds.len()).copied().flatten();
        let id = match kind {
            Some(_) => format!("SYN-{n}"),
            None => format!("doc:notes/{n}.md"),
        };
        let title = (n % 11 != 0).then(|| format!("Note {}", n % 2));
        let body = format!("{}the {word} flush\n", "filler\n".repeat(n / 100));
        let path = format!("notes/{n:03}.md");
        file(&conn, &id, &path, title.as_deref(), &body, kind)?;
    }
    for (id, path) in [
        ("syn-0", "case/lower.md"),
        ("Syn-0", "case/mixed.md"),
        ("SYN-0", "twice/b.md"),
        ("SYN-0", "twice/a.md"),
    ] {
        file(&conn, id, path, Some("Note 0"), "the ledger flush\n", None)?;
    }
    Ok(conn)
}

/// `nearest` as it was, with the path as the last key: two files of one ID
/// and one score had no stated order.
fn old_nearest(
    conn: &Connection,
    expression: &str,
    kinds: &[&str],
    limit: usize,
) -> rusqlite::Result<Vec<Row>> {
    let quoted: Vec<String> = kinds.iter().map(|k| format!("'{k}'")).collect();
    let filter = match kinds {
        [] => String::new(),
        _ => format!(
            " AND id IN (SELECT id FROM records WHERE kind IN ({}))",
            quoted.join(",")
        ),
    };
    let sql = format!(
        "SELECT id, title, path FROM fts WHERE fts MATCH ?1{filter} \
         ORDER BY bm25(fts, 10.0, 5.0, 2.0, 1.0), id, path LIMIT ?2"
    );
    let mut statement = conn.prepare(&sql)?;
    let rows = statement.query_map((expression, limit), |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })?;
    rows.collect()
}

#[test]
fn ties_cut_and_sort_as_the_one_statement_did() -> TestResult {
    let conn = kb()?;
    let queries = [
        "ledger",
        "harbor",
        "quartz flush",
        "flush",
        "note",
        "ledger harbor",
    ];
    for text in queries {
        let any = match_expression(text).ok_or("no expression")?;
        for limit in LIMITS {
            for kinds in KINDS {
                let got = nearest(&conn, text, limit, kinds)?;
                let old = old_nearest(&conn, &any, kinds, limit)?;
                assert_eq!(got, old, "{text} {limit} {kinds:?}");
            }
            for (every, expression) in [(false, any.clone()), (true, any.replace(" OR ", " AND "))]
            {
                let got: Vec<Row> = (ranked(&conn, text, every, limit)?.into_iter())
                    .map(|(hit, _)| (hit.id, hit.title, hit.path))
                    .collect();
                let old = old_nearest(&conn, &expression, &[], limit)?;
                assert_eq!(got, old, "{text} {every} {limit}");
            }
        }
    }
    // Ties reach past every limit, and each kind asked for has rows.
    assert_eq!(nearest(&conn, "flush", 50, &["decision"])?.len(), 50);
    assert!(nearest(&conn, "flush", 50, &["runbook"])?.is_empty());
    Ok(())
}

#[test]
fn no_words_and_no_rows_asked_answer_nothing() -> TestResult {
    let conn = kb()?;
    for text in ["", "  ", "a ! b"] {
        assert!(nearest(&conn, text, 10, &[])?.is_empty());
        assert!(ranked(&conn, text, true, 10)?.is_empty());
        assert!(typo(&conn, text, 10)?.is_empty());
    }
    assert!(nearest(&conn, "ledger", 0, &[])?.is_empty());
    assert!(ranked(&conn, "ledger", true, 0)?.is_empty());
    Ok(())
}

#[test]
fn inside_a_transaction_none_is_begun_or_ended() -> TestResult {
    let conn = kb()?;
    let tx = conn.unchecked_transaction()?;
    nearest(&tx, "ledger", 3, &["decision"])?;
    typo(&tx, "ledgr", 3)?;
    assert!(!conn.is_autocommit());
    drop(tx);
    nearest(&conn, "ledger", 3, &["decision"])?;
    typo(&conn, "ledgr", 3)?;
    assert!(conn.is_autocommit());
    Ok(())
}

/// The typo tier as it was: every row read through `tri`.
fn old_typo(conn: &Connection, text: &str, limit: usize) -> rusqlite::Result<Vec<Near>> {
    let mut statement = conn.prepare("SELECT id, title, path FROM tri ORDER BY rowid")?;
    let rows = statement.query_map([], |r| {
        Ok(Hit {
            id: r.get(0)?,
            title: r.get(1)?,
            path: r.get(2)?,
        })
    })?;
    let mut found = Vec::new();
    for hit in rows {
        found.extend(closest(text, hit?, tolerance(text)));
    }
    found
        .sort_by(|a: &Near, b| (a.1, a.2, &a.0.id, &a.0.path).cmp(&(b.1, b.2, &b.0.id, &b.0.path)));
    found.truncate(limit);
    Ok(found)
}

#[test]
fn the_typo_tier_answers_as_it_did() -> TestResult {
    let conn = kb()?;
    // Past one batch of 4096 rows.
    let tx = conn.unchecked_transaction()?;
    for n in 0..4200 {
        let title = format!("Spindle {}", n % 40);
        file(
            &tx,
            &format!("part-{n}"),
            &format!("parts/{n}.md"),
            Some(&title),
            "x\n",
            None,
        )?;
    }
    tx.commit()?;
    for text in [
        "ledgr",
        "SYN-1O",
        "syn-0",
        "spindel 3",
        "part-419",
        "Note 1",
        "nowhere",
    ] {
        for limit in LIMITS {
            assert_eq!(
                typo(&conn, text, limit)?,
                old_typo(&conn, text, limit)?,
                "{text} {limit}"
            );
        }
    }
    assert!(!typo(&conn, "part-419", 50)?.is_empty());
    Ok(())
}

/// The stored columns are named by position: the ID first and, in `tri`, the
/// title second and the path last.
#[test]
fn the_stored_columns_read_are_the_schema_columns() -> TestResult {
    for (table, columns) in [
        ("fts", "id, title, summary, body, path UNINDEXED"),
        ("tri", "id, title, body, path UNINDEXED"),
    ] {
        let made = format!("CREATE VIRTUAL TABLE {table} USING fts5({columns},");
        assert!(
            ddl(true).contains(&made),
            "{table}: c0.. in search.rs follow these columns"
        );
    }
    Ok(())
}

/// The work, counted: no body of a row that is not shown is loaded. FTS5
/// loads every column of a row it gives, and each such body here is longer
/// than this connection allows a value.
#[test]
fn no_body_is_loaded_for_a_row_that_is_not_shown() -> TestResult {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    for n in 0..3 {
        let title = "ledger ledger ledger ledger";
        let id = format!("SYN-{n}");
        file(
            &conn,
            &id,
            &format!("{id}.md"),
            Some(title),
            "ledger\n",
            Some("decision"),
        )?;
    }
    let long = format!("ledger {}", "filler ".repeat(3000));
    for n in 0..100 {
        let id = format!("doc:{n}.md");
        file(&conn, &id, &format!("{n}.md"), Some("Plain"), &long, None)?;
    }
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 8000)?;
    assert!(old_nearest(&conn, "\"ledger\"", &["decision"], 3).is_err());
    assert!(old_typo(&conn, "SYN-l", 3).is_err());
    assert_eq!(nearest(&conn, "ledger", 3, &[])?.len(), 3);
    assert_eq!(nearest(&conn, "ledger", 10, &["decision"])?.len(), 3);
    assert_eq!(ranked(&conn, "ledger", true, 3)?.len(), 3);
    assert_eq!(typo(&conn, "SYN-l", 3)?.len(), 3);
    Ok(())
}

/// A matched row that the stored table lost is damage, which rebuilds the
/// index, as when FTS5 itself read the row.
#[test]
fn a_matched_row_that_is_not_stored_is_damage() -> TestResult {
    let conn = kb()?;
    conn.execute_batch("DELETE FROM fts_content")?;
    for kinds in [&[][..], &["decision"][..]] {
        let error = nearest(&conn, "ledger", 3, kinds).err().ok_or("answered")?;
        let crate::error::KbError::Sqlite(error) = error else {
            return Err(format!("{error:?}").into());
        };
        assert!(unusable(&error), "{kinds:?} {error}");
    }
    assert!(ranked(&conn, "ledger", true, 3).is_err());
    Ok(())
}
