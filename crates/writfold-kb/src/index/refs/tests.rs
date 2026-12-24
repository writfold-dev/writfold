use super::replace;
use crate::index::schema::ddl;
use crate::model::Reference;
use rusqlite::Connection;

type TestResult = Result<(), Box<dyn std::error::Error>>;
/// (rowid, ord, line, token).
type Row = (i64, usize, u32, String);

fn mention(line: u32, token: &str) -> Reference {
    Reference {
        line,
        src: "doc:a.md".into(),
        rel: "mention".into(),
        token: token.into(),
        origin: "mention",
        status: String::new(),
        cite: None,
    }
}

fn write(conn: &mut Connection, references: &[Reference]) -> rusqlite::Result<u64> {
    let before = conn.total_changes();
    let tx = conn.transaction()?;
    replace(&tx, "a.md", references)?;
    tx.commit()?;
    Ok(conn.total_changes() - before)
}

fn rows(conn: &Connection) -> rusqlite::Result<Vec<Row>> {
    conn.prepare("SELECT rowid, ord, line, token FROM refs ORDER BY ord")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect()
}

fn file(tokens: &[&str]) -> Vec<Reference> {
    (tokens.iter().zip(1..))
        .map(|(t, line)| mention(line, t))
        .collect()
}

/// Each edit leaves the rows of the file that is written, and a row whose
/// token stays keeps its rowid.
#[test]
fn rows_move_repeat_swap_and_disappear() -> TestResult {
    let mut conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    let edits: [&[&str]; 10] = [
        &["A", "B", "C"],
        &["A", "B", "C", "D"],
        &["Z", "A", "B", "C", "D"],
        &["Z", "B", "A", "C", "D"],
        &["Z", "B", "A", "A", "C", "D", "A"],
        &["D", "C", "A", "A", "B", "Z"],
        &["D", "A", "Z"],
        &[],
        &["B", "B", "B"],
        &["B"],
    ];
    let mut was: Vec<Row> = Vec::new();
    for tokens in edits {
        write(&mut conn, &file(tokens))?;
        let now = rows(&conn)?;
        let said: Vec<(usize, u32, &str)> = now.iter().map(|r| (r.1, r.2, r.3.as_str())).collect();
        let wanted: Vec<(usize, u32, &str)> = (tokens.iter().enumerate())
            .zip(1..)
            .map(|((ord, t), line)| (ord, line, *t))
            .collect();
        assert_eq!(said, wanted);
        for token in tokens {
            let ids = |rows: &[Row]| -> Vec<i64> {
                let of = rows.iter().filter(|r| r.3 == *token);
                let mut ids: Vec<i64> = of.map(|r| r.0).collect();
                ids.sort_unstable();
                ids
            };
            let (old, new) = (ids(&was), ids(&now));
            let kept = old.iter().filter(|id| new.contains(id)).count();
            assert_eq!(kept, old.len().min(new.len()), "{token} of {tokens:?}");
        }
        was = now;
    }
    Ok(())
}

#[test]
fn rows_that_stay_are_not_written() -> TestResult {
    let mut conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    write(&mut conn, &file(&["A", "B", "C"]))?;
    assert_eq!(write(&mut conn, &file(&["A", "B", "C"]))?, 0);
    assert_eq!(write(&mut conn, &file(&["A", "B", "C", "D"]))?, 1);
    let mut changed = file(&["A", "B", "C", "D"]);
    if let Some(r) = changed.get_mut(1) {
        r.status = "moot".into();
    }
    assert_eq!(write(&mut conn, &changed)?, 1);
    Ok(())
}
