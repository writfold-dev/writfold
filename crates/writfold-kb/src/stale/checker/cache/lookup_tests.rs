use super::{Cite, Connection, EXACT, FALLBACK, Lookup, Result, VERDICT};
use rusqlite::{Params, StatementStatus};

fn database() -> Result<Connection> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(&crate::index::schema::ddl(true))?;
    Ok(db)
}

fn plan(db: &Connection, query: &str, params: impl Params) -> Result<String> {
    let rows = db
        .prepare(&format!("EXPLAIN QUERY PLAN {query}"))?
        .query_map(params, |r| r.get::<_, String>(3))?
        .collect::<Result<Vec<_>>>()?;
    Ok(rows.join("\n"))
}

#[test]
fn exact_and_fallback_seek_without_sorting() -> Result<()> {
    let db = database()?;
    let exact = plan(&db, EXACT, ("raw", "checker:web", "p", 1))?;
    let fallback = plan(&db, FALLBACK, ("raw", "checker:web"))?;
    for steps in [&exact, &fallback] {
        assert!(steps.contains("SEARCH k USING INDEX"), "{steps}");
        assert!(steps.contains("SEARCH c USING"), "{steps}");
        assert!(!steps.contains("TEMP B-TREE"), "{steps}");
    }
    assert!(
        fallback.contains("COVERING INDEX citations_raw (raw=?)"),
        "{fallback}"
    );
    Ok(())
}

/// Wrong-checker rows force a full equal-token range on a miss. Exercise
/// both many distinct ranges and interleaved repeats of two large ranges.
#[test]
fn probe_each_occurrence_but_walk_each_fallback_range_once() -> crate::error::Result<()> {
    let db = database()?;
    db.execute_batch(
        "WITH RECURSIVE seq(i) AS (VALUES(0) UNION ALL SELECT i+1 FROM seq WHERE i<511)
         INSERT INTO citations(path,ord,line,illustrative,complete,fields,raw)
         SELECT 'p',i,i,0,1,'',CASE WHEN i<256 THEN 'token'||i ELSE 'repeat'||(i%2) END FROM seq;
         INSERT INTO cite_checks(path,ord,repo_head,verdict,checked_at)
         SELECT path,ord,'checker:web2','gone','today' FROM citations;
         UPDATE cite_checks SET repo_head='checker:web@1:r9',verdict='fresh' WHERE ord=511;",
    )?;
    let lookup = Lookup::default();
    let cites = crate::stale::effective::cites(&db, "p")?;
    assert_eq!(cites.len(), 512);
    for cite in cites {
        let row = lookup.row(&db, "web", &cite)?;
        let expected = (cite.raw == "repeat1").then_some("fresh");
        assert_eq!(row.as_ref().map(|r| r.said.as_str()), expected);
    }
    for (sql, runs) in [(EXACT, 512), (FALLBACK, 258), (VERDICT, 128)] {
        let statement = db.prepare_cached(sql)?;
        assert_eq!(statement.get_status(StatementStatus::Run), runs, "{sql}");
        let steps = statement.get_status(StatementStatus::VmStep);
        assert!(steps < 512 * 100, "{steps} VM steps: {sql}");
    }
    Ok(())
}

#[test]
fn exact_then_path_then_ordinal_for_the_same_raw_and_checker_only() -> Result<()> {
    let db = database()?;
    db.execute_batch(
        "INSERT INTO citations(path,ord,line,illustrative,complete,fields,raw) VALUES
            ('b',1,1,0,1,'','same'),('a',3,1,0,1,'','same'),('a',2,1,0,1,'','same'),
            ('a',1,1,0,1,'','other'),('a',0,1,0,1,'','same');
         INSERT INTO cite_checks(path,ord,repo_head,verdict,checked_at) VALUES
            ('b',1,'checker:web','fresh','today'),('a',3,'checker:web','gone','today'),
            ('a',2,'checker:web@1:r9','changed','today'),('a',1,'checker:web','gone','today'),
            ('a',0,'checker:web2','gone','today');",
    )?;
    let lookup = Lookup::default();
    let read = |name, path: &str, ord| {
        let cite = Cite {
            path: path.into(),
            ord,
            raw: "same".into(),
            ..Cite::default()
        };
        lookup.row(&db, name, &cite).map(|row| row.map(|r| r.said))
    };
    assert_eq!(read("web", "a", 0)?.as_deref(), Some("changed"));
    assert_eq!(read("web", "b", 1)?.as_deref(), Some("fresh"));
    assert_eq!(read("web", "a", 3)?.as_deref(), Some("gone"));
    assert_eq!(read("web", "a", 1)?.as_deref(), Some("changed"));
    assert_eq!(read("web2", "draft", 1)?.as_deref(), Some("gone"));
    assert_eq!(read("we", "draft", 1)?, None);
    Ok(())
}
