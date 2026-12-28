use super::{of, whole};
use crate::index::schema::ddl;
use crate::index::schema::{MENTION_EDGES, MENTION_EDGES_OF};
use rusqlite::{Connection, Transaction};

/// Two records, one alias of one of them, one alias of both, a duplicate,
/// and in two files a reference of every shape the edge statements read,
/// among words that name nothing: each as what an author wrote and, where
/// a scan could find it in prose, as a candidate.
fn made(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch(&ddl(false))?;
    tx.execute_batch(
        "INSERT INTO records(id, kind, path, line, extra) VALUES
           ('A-1', 'ticket', 'a.md', 1, '{}'), ('B-2', 'ticket', 'b.md', 1, '{}');
         INSERT INTO aliases VALUES ('one', 'A-1', 'x'), ('both', 'A-1', 'x'),
           ('both', 'B-2', 'x'), ('B-2', 'A-1', 'x');
         INSERT INTO dups VALUES ('dup.md', 'A-1');
         INSERT INTO names VALUES (1, 'a.md', 'A-1', NULL), (2, 'b.md', 'B-2', NULL),
           (3, 'dup.md', 'A-1', NULL);",
    )?;
    let tokens = [
        "A-1",
        "B-2",
        "one",
        "both",
        "path:a.md",
        "path:none.md",
        "code:src/lib.rs",
        "commit:abc1234",
        "pr:12",
        "kind:ticket",
        "relation:fixes",
        "lifecycle:done",
        "project:x",
        "deadbeef",
        "0a1b2c3d",
    ];
    let mut insert =
        tx.prepare("INSERT INTO refs VALUES (?1, ?2, ?2, ?3, 'mentions', ?4, ?5, 'ok', NULL)")?;
    let mut candidate = tx.prepare("INSERT INTO mentions VALUES (?1, ?2, ?3)")?;
    for (file, path, src) in [(1, "a.md", "A-1"), (2, "b.md", "B-2"), (3, "dup.md", "A-1")] {
        let mut ord = 0_i64;
        for token in tokens {
            for origin in ["cite", "field"] {
                insert.execute((path, ord, src, token, origin))?;
                ord += 1;
            }
            // A scan keeps no token with a prefix that names a file or a
            // node outside the KB.
            if !token.contains(':') || token.starts_with("project:") {
                candidate.execute((token, file, ord))?;
            }
        }
    }
    Ok(())
}

fn edges(tx: &Transaction<'_>) -> rusqlite::Result<Vec<String>> {
    tx.prepare(
        "SELECT concat_ws('|', src, rel, dst, origin, status, prov_path, prov_line)
         FROM edges ORDER BY 1",
    )?
    .query_map([], |row| row.get(0))?
    .collect()
}

#[test]
fn the_edges_of_every_file_are_the_edges_of_the_whole() -> rusqlite::Result<()> {
    let mut connection = Connection::open_in_memory()?;
    let tx = connection.transaction()?;
    made(&tx)?;
    whole(&tx)?;
    let all = edges(&tx)?;
    assert!(
        all.iter()
            .any(|edge| edge.contains("|mentions|B-2|mention|"))
    );
    for dst in ["|A-1|", "|B-2|", "|code:", "|commit:", "|pr:", "|kind:"] {
        assert!(
            all.iter().any(|edge| edge.contains(dst)),
            "no edge to {dst}"
        );
    }
    let paths = ["a.md", "b.md", "dup.md"].map(String::from);
    of(&tx, &paths)?;
    assert_eq!(edges(&tx)?, all);
    for path in paths {
        of(&tx, &[path])?;
        assert_eq!(edges(&tx)?, all);
    }
    Ok(())
}

/// The edges of the candidates read the candidates that a key names, or
/// those of the affected files; neither reads every candidate.
#[test]
fn the_edges_of_the_candidates_read_no_candidate_that_names_nothing() -> rusqlite::Result<()> {
    let mut connection = Connection::open_in_memory()?;
    let tx = connection.transaction()?;
    made(&tx)?;
    tx.execute_batch("CREATE TEMP TABLE IF NOT EXISTS affected(path TEXT PRIMARY KEY)")?;
    let by_key = "SEARCH m USING PRIMARY KEY (token=?)";
    let by_file = "SEARCH m USING COVERING INDEX mentions_file (file=?)";
    for (statements, wanted) in [(MENTION_EDGES, by_key), (MENTION_EDGES_OF, by_file)] {
        for sql in statements {
            let plan: Vec<String> = tx
                .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?
                .query_map([], |row| row.get(3))?
                .collect::<rusqlite::Result<_>>()?;
            assert!(plan.iter().any(|step| step == wanted), "{plan:?}");
            assert!(
                !plan.iter().any(|step| step.starts_with("SCAN m")),
                "{plan:?}"
            );
        }
    }
    Ok(())
}
