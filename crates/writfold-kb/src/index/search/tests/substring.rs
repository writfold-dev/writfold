//! `substring` against the three `LIKE` statements it replaced (#1234).
use super::super::{Hit, substring};
use crate::index::busy::unusable;
use crate::index::schema::DDL;
use rusqlite::Connection;
use rusqlite::limits::Limit;
use std::collections::BTreeSet;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The tier as it was: one `LIKE` over `tri` for the ID, the title and the
/// body, escaped when the text holds `%`, `_` or a backslash.
fn old(conn: &Connection, text: &str, limit: usize) -> rusqlite::Result<Vec<Hit>> {
    if text.chars().count() < 3 {
        return Ok(Vec::new());
    }
    let escaped = text.contains(['%', '_', '\\']);
    let mut pattern = String::from("%");
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    let escape = if escaped { " ESCAPE '\\'" } else { "" };
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for column in ["id", "title", "body"] {
        let sql = format!(
            "SELECT id, title, path FROM tri WHERE {column} LIKE ?1{escape} ORDER BY id, path"
        );
        let mut statement = conn.prepare(&sql)?;
        let mut rows = statement.query([&pattern])?;
        while let Some(r) = rows.next()? {
            let hit = Hit {
                id: r.get(0)?,
                title: r.get(1)?,
                path: r.get(2)?,
            };
            if found.len() < limit && seen.insert(hit.path.clone()) {
                found.push(hit);
            }
        }
    }
    Ok(found)
}

fn file(conn: &Connection, id: &str, path: &str, title: Option<&str>, body: &str) -> TestResult {
    conn.execute(
        "INSERT INTO tri (id, title, body, path) VALUES (?1, ?2, ?3, ?4)",
        (id, title, body, path),
    )?;
    Ok(())
}

fn kb() -> Result<Connection, Box<dyn std::error::Error>> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(DDL)?;
    for n in (0..60_usize).rev() {
        let title = (n % 7 != 0).then(|| format!("Ledger note {}", n % 3));
        let body = format!("{}flush the harbor {n}\n", "filler\n".repeat(n % 4));
        let (id, path) = (format!("SYN-{n}"), format!("notes/{n:02}.md"));
        file(&conn, &id, &path, title.as_deref(), &body)?;
    }
    for (id, path, title, body) in [
        ("twice", "twice/b.md", "Harbor", "one quartz\n"),
        ("twice", "twice/a.md", "Harbor", "one quartz\n"),
        (
            "doc:a_b.md",
            "a_b.md",
            "100% done",
            "C:\\tmp\\x and a_b or axb, 100 done\n",
        ),
        (
            "doc:q.md",
            "q.md",
            "He said \"quartz\"",
            "say \"when\" to the café and the CAFÉ\n",
        ),
        (
            "doc:u.md",
            "u.md",
            "Ünicode ÉTÉ",
            "straße, STRASSE, Ωmega ωmega; syn-5 flush\n",
        ),
        (
            "doc:nul.md",
            "nul.md",
            "Plain",
            "before\0zebra crossing, before the harbor\n",
        ),
    ] {
        file(&conn, id, path, Some(title), body)?;
    }
    Ok(conn)
}

#[test]
fn one_match_answers_as_the_three_statements_did() -> TestResult {
    let conn = kb()?;
    let long = "flush the harbor ".repeat(200);
    let texts = [
        "SYN-5",
        "syn-5",
        "Ledger",
        "LEDGER NOTE 1",
        "harbor",
        "flush the",
        "quartz",
        "twice",
        "nowhere",
        "100%",
        "0% d",
        "a_b",
        "A_B",
        "C:\\tmp",
        "p\\x",
        "\"quartz\"",
        "say \"when",
        "\"\"\"",
        "café",
        "CAFÉ",
        "Café",
        "été",
        "ÉTÉ",
        "straße",
        "STRASSE",
        "ωmega",
        "Ωme",
        "zebra",
        "before",
        "a*b",
        "a AND b",
        "NEAR(",
        "ab",
        "é",
        "",
        "%",
        "_%_",
        &long,
    ];
    let mut hits = 0;
    for text in texts {
        for limit in [0, 1, 3, 50, 100] {
            let got = substring(&conn, text, limit)?;
            assert_eq!(got, old(&conn, text, limit)?, "{text:?} {limit}");
            hits += got.len();
            assert!(conn.is_autocommit());
        }
    }
    assert!(hits > 500, "{hits}");
    let twice: Vec<String> = (substring(&conn, "twice", 2)?.into_iter())
        .map(|hit| hit.path)
        .collect();
    assert_eq!(twice, ["twice/a.md", "twice/b.md"]);
    let tx = conn.unchecked_transaction()?;
    substring(&tx, "harbor", 3)?;
    assert!(!conn.is_autocommit());
    Ok(())
}

/// The work, counted. Every stored body here is longer than the connection
/// allows a value, so loading one is an error: a miss loads no stored row,
/// and hits of the ID or title that fill the rows load no body.
#[test]
fn a_body_is_read_only_by_the_body_tier() -> TestResult {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(DDL)?;
    let long = format!("harbor {}", "filler ".repeat(3000));
    for n in 0..50 {
        let (id, path) = (format!("SYN-{n}"), format!("{n}.md"));
        file(&conn, &id, &path, Some("Ledger_note"), &long)?;
    }
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 8000)?;
    for text in ["qqq", "a_b", "100%"] {
        assert!(substring(&conn, text, 3)?.is_empty());
    }
    // The statements loaded bodies to test an ID, and every one to escape.
    assert!(old(&conn, "a_b", 3).is_err());
    assert!(old(&conn, "SYN-", 3).is_err());
    assert_eq!(substring(&conn, "SYN-", 3)?.len(), 3);
    assert_eq!(substring(&conn, "ledger_", 3)?.len(), 3);
    assert!(substring(&conn, "harbor", 3).is_err());
    assert!(conn.is_autocommit());
    // A miss reads no stored row at all: with none left it still answers.
    conn.execute_batch("DELETE FROM tri_content")?;
    assert!(substring(&conn, "qqq", 3)?.is_empty());
    Ok(())
}

#[test]
fn a_matched_row_that_is_not_stored_is_damage() -> TestResult {
    let conn = kb()?;
    conn.execute_batch("DELETE FROM tri_content")?;
    let error = substring(&conn, "harbor", 3).err().ok_or("answered")?;
    let crate::error::KbError::Sqlite(error) = error else {
        return Err(format!("{error:?}").into());
    };
    assert!(unusable(&error), "{error}");
    Ok(())
}
