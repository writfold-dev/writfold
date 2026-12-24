use super::{of, whole};
use crate::index::schema::ddl;
use rusqlite::{Connection, Transaction};

/// Two records, one alias of one of them, one alias of both, a duplicate,
/// and in two files a reference of every shape the edge statements read,
/// among words that name nothing.
fn made(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch(&ddl(false))?;
    tx.execute_batch(
        "INSERT INTO records(id, kind, path, line, extra) VALUES
           ('A-1', 'ticket', 'a.md', 1, '{}'), ('B-2', 'ticket', 'b.md', 1, '{}');
         INSERT INTO aliases VALUES ('one', 'A-1', 'x'), ('both', 'A-1', 'x'),
           ('both', 'B-2', 'x'), ('B-2', 'A-1', 'x');
         INSERT INTO dups VALUES ('dup.md', 'A-1');",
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
    for (path, src) in [("a.md", "A-1"), ("b.md", "B-2"), ("dup.md", "A-1")] {
        let mut ord = 0_i64;
        for token in tokens {
            for origin in ["mention", "cite", "field"] {
                insert.execute((path, ord, src, token, origin))?;
                ord += 1;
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
