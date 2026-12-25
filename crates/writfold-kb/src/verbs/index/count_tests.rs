//! The counts of `index status` against the statements they replaced
//! (#1259), and what each reads.
use super::counts::{EDGES, UNRESOLVED, counted};
use crate::index::schema::ddl;
use rusqlite::Connection;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const OLD: [(&str, &str); 3] = [
    (
        "edges",
        "SELECT COUNT(*) FROM edges WHERE origin <> 'mention'",
    ),
    (
        "mentions",
        "SELECT COUNT(*) FROM edges WHERE origin = 'mention'",
    ),
    (
        "unresolved",
        "SELECT COUNT(*) FROM refs NOT INDEXED WHERE origin <> 'mention' AND NOT EXISTS (SELECT 1 FROM edges e WHERE e.prov_path = refs.path AND e.prov_line = refs.line AND e.src = refs.src AND e.rel = refs.rel)",
    ),
];

/// References of every origin, some with an edge and some with none, and the
/// same references again after the files are removed and written anew, as a
/// refresh does.
#[test]
fn the_counts_are_those_of_the_old_statements() -> TestResult {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    let agree = |what: &str| -> TestResult {
        let new = counted(&conn)?;
        for (label, sql) in OLD {
            let old: usize = conn.query_row(sql, [], |r| r.get(0))?;
            let got = new.iter().find(|(l, _)| *l == label).map(|(_, n)| *n);
            assert_eq!(got, Some(old), "{what}: {label}");
            assert!(old > 0 || what == "empty", "{what}: {label}");
        }
        Ok(())
    };
    agree("empty")?;
    let origins = ["authored", "derived", "mention"];
    for round in 0..3 {
        for file in 0..20 {
            let path = format!("{file}.md");
            conn.execute("DELETE FROM refs WHERE path = ?1", [&path])?;
            conn.execute("DELETE FROM edges WHERE prov_path = ?1", [&path])?;
            for ord in 0..(9 + round) {
                let origin = origins.get((file + ord) % 3).copied().unwrap_or_default();
                let src = format!("S-{file}");
                // A candidate is no row of `refs` (#1364); its edge is counted.
                if origin != "mention" {
                    conn.execute(
                        "INSERT INTO refs VALUES (?1, ?2, ?2, ?3, 'r', 't', ?4, 'ok', NULL)",
                        (&path, ord, &src, origin),
                    )?;
                }
                if (file + ord + round) % 4 != 0 {
                    conn.execute(
                        "INSERT INTO edges VALUES (?1, 'r', ?2, ?3, 'ok', ?4, ?5, NULL)",
                        (&src, format!("D-{ord}"), origin, &path, ord),
                    )?;
                }
            }
        }
        agree("filled")?;
    }
    Ok(())
}

fn plan(conn: &Connection, sql: &str) -> rusqlite::Result<Vec<String>> {
    conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?
        .query_map([], |r| r.get::<_, String>(3))?
        .collect()
}

/// The unresolved count reads the index of the references, never `refs`,
/// and the edges are read once.
#[test]
fn the_unresolved_count_reads_the_index_and_the_edges_once() -> TestResult {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    let unresolved = plan(&conn, UNRESOLVED)?;
    assert!(
        (unresolved.iter()).any(|s| s == "SCAN refs USING COVERING INDEX refs_authored"),
        "{unresolved:?}"
    );
    let edges = plan(&conn, EDGES)?;
    assert_eq!(edges.len(), 1, "{edges:?}");
    Ok(())
}
