//! Tables of the index that disagree with each other cost one rebuild
//! (#1223). A row that a match names and the stored text does not hold
//! fails the read; the same error from a second read of the current
//! index is the evidence, whatever SQLite's check of the file says, and
//! one process rebuilds, however many met it. SQLite's check does find a
//! row missing from a full-text table; it does not find one missing from
//! the table of paths, which is the case that needs the rule.
mod support;

use rusqlite::Connection;
use support::index::index_files;
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::verbs::find::Filter;

const ID: &str = "HBR-101";

fn verbs() -> [Verb; 3] {
    [
        Verb::Find {
            text: ID.into(),
            filter: Filter::default(),
            signatures: false,
        },
        Verb::Why {
            text: ID.into(),
            sections: Vec::new(),
        },
        Verb::Context {
            target: ID.into(),
            depth: 1,
        },
    ]
}

/// The answer without the lines that say how the index was come by.
fn answer(text: &str) -> String {
    text.lines()
        .filter(|line| !line.contains("index=") && !line.contains("the stored index was damaged"))
        .collect::<Vec<_>>()
        .join("\n")
}

const FILE: &str = "ktlo/2026/hbr-101-slow-ledger-flush.md";

/// Delete one row of a table of the index; the other tables keep theirs.
fn drop_row(w: &World, table: &str, of: &str) -> TestResult {
    let conn = Connection::open(w.index()?)?;
    let sql = format!("DELETE FROM {table} WHERE {of}");
    assert_eq!(conn.execute(&sql, [])?, 1, "{sql}");
    Ok(())
}

/// What SQLite's check says of the current index file.
fn check(w: &World) -> TestResult<String> {
    let conn = Connection::open(w.index()?)?;
    Ok(conn.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))?)
}

fn rebuilt(text: &str) -> bool {
    text.contains("the stored index was damaged") && text.contains("and has been rebuilt")
}

/// The stored text of a record is gone and its entries are left. `find`
/// and `why` read that text: each rebuilds once and answers as from a
/// sound index. `context` reads no stored text (#1258), so it answers
/// right from the index as it is and rebuilds nothing.
#[test]
fn a_row_missing_from_the_stored_text_costs_one_rebuild_and_the_answer_is_right() -> TestResult {
    for verb in verbs() {
        let meets = !matches!(verb, Verb::Context { .. });
        let w = world(&[])?;
        let (right, right_exit) = w.run(&w.request(verb.clone()))?;
        let before = w.index()?;
        let row = format!("id = (SELECT min(id) FROM fts_content WHERE c0 = '{ID}')");
        drop_row(&w, "fts_content", &row)?;
        let (text, exit) = w.run(&w.request(verb.clone()))?;
        assert_eq!(exit, right_exit, "{verb:?}: {text}");
        assert_eq!(answer(&text), answer(&right), "{verb:?}");
        assert_eq!(
            rebuilt(&text) && text.contains("index=rebuilt"),
            meets,
            "{verb:?}: {text}"
        );
        assert_eq!(index_files(&w)?.len(), 1, "{verb:?}");
        let after = w.index()?;
        assert_eq!(after != before, meets, "{verb:?}");
        // The next command rebuilds nothing.
        let (text, exit) = w.run(&w.request(verb.clone()))?;
        assert_eq!(exit, right_exit, "{verb:?}: {text}");
        assert!(
            !text.contains("damaged") && text.contains("index=fresh"),
            "{verb:?}: {text}"
        );
        assert_eq!(w.index()?, after, "{verb:?}");
    }
    Ok(())
}

/// A row of the table of paths is lost. Every b-tree is sound and FTS5's
/// own check does not look at that table, so SQLite's check says `ok`;
/// `kb context` reads the paths of the runs that mention a record from it
/// and meets a match without a row. The same error twice on the current
/// index is the evidence: one rebuild, and the right answer.
#[test]
fn a_lost_row_of_paths_is_rebuilt_though_sqlites_check_is_clean() -> TestResult {
    let context = verbs()[2].clone();
    let w = world(&[])?;
    let (right, right_exit) = w.run(&w.request(context.clone()))?;
    let before = w.index()?;
    let mentions = "path = (SELECT min(path) FROM text_rows WHERE path LIKE 'runs/%' AND row IN \
                    (SELECT rowid FROM fts WHERE fts MATCH '\"HBR-101\"'))";
    drop_row(&w, "text_rows", mentions)?;
    assert_eq!(check(&w)?, "ok");
    let (text, exit) = w.run(&w.request(context.clone()))?;
    assert_eq!(exit, right_exit, "{text}");
    assert!(rebuilt(&text) && text.contains("index=rebuilt"), "{text}");
    assert!(
        text.contains("a matched row is missing from the table of paths"),
        "{text}"
    );
    assert_eq!(answer(&text), answer(&right));
    assert_ne!(w.index()?, before);
    assert_eq!(index_files(&w)?.len(), 1);
    let (text, exit) = w.run(&w.request(context))?;
    assert_eq!(exit, right_exit, "{text}");
    assert!(
        !text.contains("damaged") && text.contains("index=fresh"),
        "{text}"
    );
    Ok(())
}

/// A record's row is gone from the full-text table and still in the
/// trigram table. Both tables are sound and no read meets an error, so
/// no command can know: `index check` finds it by comparing, and a check
/// rebuilds nothing.
#[test]
fn a_row_gone_from_one_table_alone_is_found_by_index_check() -> TestResult {
    let w = world(&[])?;
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{text}");
    let before = w.index()?;
    let row = format!("rowid = (SELECT row FROM text_rows WHERE path = '{FILE}')");
    drop_row(&w, "fts", &row)?;
    assert_eq!(check(&w)?, "ok");
    let (text, exit) = w.run(&w.request(Verb::IndexCheck))?;
    assert_eq!(exit, 1, "{text}");
    assert!(text.contains("table fts [differs]"), "{text}");
    assert_eq!(w.index()?, before, "a check rebuilt");
    Ok(())
}

/// Twelve commands meet the damage at once: one of them rebuilds, and all
/// twelve answer right.
#[test]
fn twelve_processes_that_meet_the_damage_make_one_rebuild() -> TestResult {
    let find = verbs()[0].clone();
    let w = world(&[])?;
    let (right, exit) = w.run(&w.request(find.clone()))?;
    assert_eq!(exit, 0, "{right}");
    let before = w.index()?;
    let row = format!("id = (SELECT min(id) FROM fts_content WHERE c0 = '{ID}')");
    drop_row(&w, "fts_content", &row)?;
    let start = std::sync::Barrier::new(12);
    let answers: Vec<Result<(String, u8), String>> = std::thread::scope(|scope| {
        let asked: Vec<_> = (0..12)
            .map(|_| {
                scope.spawn(|| {
                    start.wait();
                    w.run(&w.request(find.clone())).map_err(|e| e.to_string())
                })
            })
            .collect();
        asked
            .into_iter()
            .map(|t| t.join().unwrap_or_else(|_| Err("a thread panicked".into())))
            .collect()
    });
    let mut rebuilds = 0;
    for got in answers {
        let (text, exit) = got?;
        assert_eq!(exit, 0, "{text}");
        assert_eq!(answer(&text), answer(&right));
        rebuilds += usize::from(rebuilt(&text));
    }
    assert_eq!(rebuilds, 1);
    assert_ne!(w.index()?, before);
    assert_eq!(index_files(&w)?.len(), 1);
    Ok(())
}
