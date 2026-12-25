//! `ranked` against the one statement it replaced (#1219).
use super::super::{Hit, LINE, Marked, marked, ranked, ranked_between};
use crate::index::build::Text;
use crate::index::query::match_expression;
use crate::index::schema::ddl;
use rusqlite::limits::Limit;
use rusqlite::{Connection, StatementStatus};
use std::path::Path;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The statement `ranked` replaced: `highlight()` of every match, then sort.
const OLD: &str = "SELECT id, title, path, highlight(fts, 3, char(2), char(3)) FROM fts \
     WHERE fts MATCH ?1 ORDER BY bm25(fts, 10.0, 5.0, 2.0, 1.0), id, path LIMIT ?2";

const QUERIES: [&str; 12] = [
    "ledger",
    "ledgers",
    "harbor",
    "quartz",
    "ledger harbor",
    "quartz spindle",
    "migrating",
    "cafe",
    "titleonly",
    "summaryonly",
    "month end flush",
    "nowhere",
];

fn old(conn: &Connection, expression: &str, limit: usize) -> rusqlite::Result<Vec<(Hit, Marked)>> {
    let mut statement = conn.prepare(OLD)?;
    let rows = statement.query_map((expression, limit), |r| {
        let body: Option<String> = r.get(3)?;
        let hit = Hit {
            id: r.get(0)?,
            title: r.get(1)?,
            path: r.get(2)?,
        };
        Ok((hit, body.as_deref().and_then(marked)))
    })?;
    rows.collect()
}

fn insert(conn: &Connection, id: &str, title: &str, summary: &str, body: &str) -> TestResult {
    let path = format!("notes/{id}.md");
    Text {
        id,
        title: Some(title),
        summary: Some(summary),
        body,
        path: &path,
    }
    .insert(conn, true)?;
    Ok(())
}

/// Several hundred files: shared words, ties, matches only in the title or
/// summary, one word on many lines and one large body.
fn fill(conn: &Connection) -> TestResult {
    conn.execute_batch("PRAGMA journal_mode = DELETE")?;
    conn.execute_batch(&ddl(true))?;
    let words = [
        "ledger",
        "harbor",
        "quartz",
        "spindle",
        "migrations",
        "café",
    ];
    for n in 0..400_usize {
        let word = words.get(n % words.len()).copied().unwrap_or_default();
        let other = words.get(n / 7 % words.len()).copied().unwrap_or_default();
        let body = format!(
            "first line\n{}the {word} and {other}\n",
            "filler\n".repeat(n % 5)
        );
        insert(
            conn,
            &format!("n{n:03}"),
            &format!("Note {}", n % 9),
            "",
            &body,
        )?;
    }
    // Equal in every column but the ID and path: the ties.
    for id in ["tie-c", "tie-a", "tie-b"] {
        insert(conn, id, "Month end", "", "flush at month end\n")?;
    }
    insert(conn, "only-title", "titleonly ledger", "", "nothing here\n")?;
    insert(
        conn,
        "only-summary",
        "Plain",
        "summaryonly harbor",
        "nothing here\n",
    )?;
    insert(conn, "many", "Plain", "", &"a quartz line\n".repeat(300))?;
    let large = format!("{}the ledger of the harbor\n", "word ".repeat(40_000));
    insert(conn, "large", "Plain", "", &large)?;
    // Longer than a part, in many lines: the match far down, one word in one
    // part and the other in a later one, and only by its stem.
    let filler = "filler words here\n".repeat(3_000);
    let parted =
        format!("{filler}\ncafé quartz\n{filler}month end of the migrations\n{filler}flush");
    insert(conn, "parted", "Plain", "", &parted)
}

fn kb() -> Result<Connection, Box<dyn std::error::Error>> {
    let conn = Connection::open_in_memory()?;
    fill(&conn)?;
    Ok(conn)
}

#[test]
fn the_two_statements_give_the_rows_and_lines_of_the_one() -> TestResult {
    let conn = kb()?;
    let mut lines = 0;
    for text in QUERIES {
        let any = match_expression(text).ok_or("no expression")?;
        for (every, expression) in [(false, any.clone()), (true, any.replace(" OR ", " AND "))] {
            for limit in [1, 3, 20, 1000] {
                let got = ranked(&conn, text, every, limit)?;
                assert_eq!(
                    got,
                    old(&conn, &expression, limit)?,
                    "{text} {every} {limit}"
                );
                lines += got.iter().filter(|(_, line)| line.is_some()).count();
                assert!(conn.is_autocommit());
            }
        }
    }
    assert!(lines > 100, "{lines}");
    // Inside a caller's transaction it begins none and ends none.
    let tx = conn.unchecked_transaction()?;
    assert_eq!(ranked(&tx, "ledger", true, 20)?.len(), 20);
    assert!(!conn.is_autocommit());
    Ok(())
}

#[test]
fn a_failed_read_leaves_no_transaction_open() -> TestResult {
    let conn = Connection::open_in_memory()?;
    fill(&conn)?;
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 1000)?;
    assert!(ranked(&conn, "quartz", true, 1000).is_err());
    assert!(conn.is_autocommit());
    Ok(())
}

fn writer(file: &Path) -> rusqlite::Result<()> {
    let conn = Connection::open(file)?;
    conn.execute_batch(
        "BEGIN IMMEDIATE; UPDATE fts SET body = 'moved\n\n\nflush' WHERE id LIKE 'tie-%'; COMMIT",
    )
}

#[test]
fn a_writer_between_the_statements_does_not_change_the_answer() -> TestResult {
    let dir = std::env::temp_dir().join(format!("writfold-ranked-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("index.sqlite");
    let conn = Connection::open(&file)?;
    fill(&conn)?;
    let before = old(&conn, "\"flush\"", 20)?;
    let refused = std::cell::Cell::new(false);
    let got = ranked_between(&conn, "\"flush\"", 20, &|| {
        refused.set(writer(&file).is_err());
    })?;
    assert_eq!(got, before);
    // The reader's lock held the writer off, and is gone now.
    assert!(refused.get());
    writer(&file)?;
    assert_ne!(ranked(&conn, "flush", true, 20)?, before);
    drop(conn);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

/// The work, counted: `highlight()` runs once for each row returned, and no
/// row beyond them is highlighted. The one statement highlighted every row
/// that entered its best rows while it scanned, here the first five. A highlighted body of the files that are
/// matched and not returned is longer than this connection allows a value,
/// so asking for any one of them is an error.
#[test]
fn highlight_is_asked_only_for_the_rows_returned() -> TestResult {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    let long = format!("{}{}", "ledger a ".repeat(100), "filler ".repeat(1800));
    for n in 0..300 {
        insert(&conn, &format!("z{n:03}"), "Plain", "", &long)?;
    }
    for n in 0..5 {
        let title = "ledger ledger ledger ledger";
        insert(&conn, &format!("ledger-{n}"), title, title, "ledger\n")?;
    }
    // A stored body is 13,500 bytes; highlighted, 13,700.
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 13_600)?;
    assert!(old(&conn, "\"ledger\"", 5).is_err());
    let got = ranked(&conn, "ledger", true, 5)?;
    assert_eq!(got.len(), 5);
    assert!(got.iter().all(|(hit, _)| hit.id.starts_with("ledger-")));
    let runs = conn.prepare_cached(LINE)?.get_status(StatementStatus::Run);
    assert_eq!(runs, 5);
    Ok(())
}

/// A long body is highlighted part by part (#1533): highlighted whole, this
/// one is longer than the connection allows a value.
#[test]
fn a_long_body_is_not_highlighted_whole() -> TestResult {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    let body = format!("top\n{}", "ledger\n".repeat(20_000));
    insert(&conn, "long", "Plain", "", &body)?;
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 150_000)?;
    assert!(old(&conn, "\"ledger\"", 5).is_err());
    let got = ranked(&conn, "ledger", true, 5)?;
    let line = got.first().and_then(|(_, line)| line.clone());
    assert_eq!(line, Some((2, "ledger".into())));
    Ok(())
}

/// The parts are tokenized as the index is.
#[test]
fn the_parts_have_the_tokenizer_of_the_index() {
    let tokenize = super::super::PARTS.split_once("tokenize = ").map(|t| t.1);
    let tokenizer = tokenize.and_then(|t| t.strip_suffix(')'));
    assert!(tokenizer.is_some_and(|t| ddl(true).contains(t)));
}

/// `काम` is one word of the query and two tokens of FTS5, which treats the
/// vowel sign as a separator: the two stand over the end of a part.
#[test]
fn a_word_over_the_end_of_a_part_is_marked_as_in_the_whole() -> TestResult {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    // The part ends at the first line end from byte 16,384 on.
    let body = format!(
        "{}\u{915}\n\u{92e}\n{}",
        "a\n".repeat(8_191),
        "a\n".repeat(9)
    );
    insert(&conn, "split", "Plain", "", &body)?;
    let want = old(&conn, "\"\u{915}\u{93e}\u{92e}\"", 5)?;
    assert_eq!(
        want.first()
            .and_then(|(_, line)| line.as_ref())
            .map(|l| l.0),
        Some(8_192)
    );
    assert_eq!(ranked(&conn, "\u{915}\u{93e}\u{92e}", true, 5)?, want);
    Ok(())
}

/// A long body that holds no word of the query is not walked: the hit is
/// on the title.
#[test]
fn a_long_body_without_the_word_is_not_read_in_parts() -> TestResult {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    insert(
        &conn,
        "long",
        "titleonly",
        "",
        &"filler words here\n".repeat(20_000),
    )?;
    conn.execute_batch(super::super::PARTS)?;
    let got = ranked(&conn, "titleonly", true, 5)?;
    assert_eq!(got.first().map(|(_, line)| line.clone()), Some(None));
    let asked = conn.prepare_cached(super::super::PART_LINE)?;
    assert_eq!(asked.get_status(StatementStatus::Run), 0);
    Ok(())
}
