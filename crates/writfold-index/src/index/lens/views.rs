//! The TEMP tables and views of a hook's view of the index.
//!
//! SQLite resolves a table name without a schema in `temp` first, so a
//! query written for the stored tables reads the view of the same name.
//! Each Phase A table is the stored rows of the paths that did not
//! change, with the rows derived now for those that did. The key tables
//! are made from those as Phase B makes them
//! ([`super::super::schema::PHASE_B_RECORDS`], then the synthesis of
//! projects, whose scan is [`derive::projects`] itself). `meta` names the
//! snapshot the view is of. Every other table of the index gets a view
//! that cannot be read.
use super::super::{Snapshot, derive, snapshot_meta};
use crate::error::{KbError, Result};
use rusqlite::Connection;
use rusqlite::types::Value;

/// The Phase A tables of the view: one row or more for each path.
const BY_PATH: [&str; 6] = [
    "files",
    "run_sidecars",
    "claims",
    "claim_aliases",
    "sections",
    "citations",
];

/// The tables the view answers for.
const COVERED: [&str; 11] = [
    "files",
    "run_sidecars",
    "claims",
    "claim_aliases",
    "sections",
    "citations",
    "cite_checks",
    "records",
    "aliases",
    "dups",
    "meta",
];

/// The tables the view is made from, and `meta` at its snapshot.
const BEFORE: &str = "
CREATE TEMP TABLE lens_gone(path TEXT PRIMARY KEY) WITHOUT ROWID;
CREATE TEMP TABLE lens_meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
CREATE TEMP TABLE lens_projects(id TEXT PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL,
                                title TEXT) WITHOUT ROWID;
CREATE TEMP VIEW meta AS
  SELECT key, value FROM main.meta WHERE key NOT IN (SELECT key FROM temp.lens_meta)
  UNION ALL SELECT key, value FROM temp.lens_meta;
";

/// The key tables, as Phase B makes them. A claimed ID goes to the first
/// claiming file in path order, and a later claimant is a duplicate. A
/// project directory that no file claims has its record at
/// `lens_projects`' path; one that a file claims without a title takes
/// the README's heading. Aliases come from the winning claims, and a
/// synthesized project is known by its name.
const KEYS: &str = "
CREATE TEMP VIEW dups AS
  SELECT c.path AS path, c.id AS id FROM claims c
  WHERE c.path <> (SELECT min(path) FROM claims WHERE id = c.id);
CREATE TEMP VIEW records AS
  SELECT c.id AS id, c.kind AS kind, c.path AS path, c.line AS line,
         coalesce(c.title, (SELECT p.title FROM temp.lens_projects p WHERE p.id = c.id)) AS title,
         c.status AS status, c.project AS project, c.created AS created,
         c.updated AS updated, c.summary AS summary, c.extra AS extra
    FROM claims c WHERE c.path = (SELECT min(path) FROM claims WHERE id = c.id)
  UNION ALL
  SELECT p.id, 'project', p.path, 1, p.title, NULL, p.name, NULL, NULL, NULL, '{}'
    FROM temp.lens_projects p WHERE NOT EXISTS (SELECT 1 FROM claims WHERE id = p.id);
CREATE TEMP VIEW aliases AS
  SELECT a.alias AS alias, c.id AS record_id, a.source AS source
    FROM claim_aliases a JOIN claims c ON c.path = a.path
    WHERE a.path NOT IN (SELECT path FROM dups)
  UNION
  SELECT p.name, p.id, 'id'
    FROM temp.lens_projects p WHERE NOT EXISTS (SELECT 1 FROM claims WHERE id = p.id);
CREATE TEMP VIEW cite_checks AS
  SELECT cc.* FROM main.cite_checks cc
  WHERE cc.path NOT IN (SELECT path FROM temp.lens_gone)
     OR EXISTS (
       SELECT 1 FROM main.citations old
       JOIN temp.lens_citations cur ON cur.path = old.path AND cur.ord = old.ord
       WHERE old.path = cc.path AND old.ord = cc.ord AND cur.raw = old.raw
     );
";

/// A name as SQL takes it.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Make `lens_<name>` on `conn` as `rows` has `name`, with its rows.
fn copy(conn: &Connection, rows: &Connection, name: &str) -> Result<()> {
    let made: String = rows.query_row(
        "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [name],
        |r| r.get(0),
    )?;
    let Some(columns) = made.strip_prefix(&format!("CREATE TABLE {name}(")) else {
        let what = format!("the table {name} is not made as a hook's view expects");
        return Err(KbError::Mismatch(what));
    };
    conn.execute_batch(&format!("CREATE TEMP TABLE lens_{name}({columns}"))?;
    let mut from = rows.prepare(&format!("SELECT * FROM {name}"))?;
    let width = from.column_count();
    let marks = vec!["?"; width].join(", ");
    let mut into = conn.prepare(&format!("INSERT INTO temp.lens_{name} VALUES ({marks})"))?;
    let mut read = from.query([])?;
    while let Some(row) = read.next()? {
        let values = (0..width)
            .map(|column| row.get::<_, Value>(column))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        into.execute(rusqlite::params_from_iter(values))?;
    }
    Ok(())
}

/// Put the view on `conn`: the stored tables without the paths `gone`,
/// with the rows of `rows` (the files that are inputs now, derived), as
/// the index of `snapshot`.
pub(super) fn put(
    conn: &Connection,
    rows: &Connection,
    gone: &[String],
    snapshot: &Snapshot,
) -> Result<()> {
    conn.execute_batch(BEFORE)?;
    for path in gone {
        conn.prepare_cached("INSERT INTO temp.lens_gone VALUES (?1)")?
            .execute([path])?;
    }
    for (key, value) in snapshot_meta(snapshot) {
        conn.prepare_cached("INSERT INTO temp.lens_meta VALUES (?1, ?2)")?
            .execute((key, &value))?;
    }
    for name in BY_PATH {
        copy(conn, rows, name)?;
        conn.execute_batch(&format!(
            "CREATE TEMP VIEW {name} AS
               SELECT * FROM main.{name} WHERE path NOT IN (SELECT path FROM temp.lens_gone)
               UNION ALL SELECT * FROM temp.lens_{name};"
        ))?;
    }
    // The scan a build makes, over the files of the view.
    for (name, (path, title)) in &derive::projects(conn)? {
        conn.prepare_cached("INSERT INTO temp.lens_projects VALUES (?1, ?2, ?3, ?4)")?
            .execute((format!("project:{name}"), name, path, title))?;
    }
    conn.execute_batch(KEYS)?;
    shut(conn)
}

/// Every table of the index that the view does not answer for gets a
/// view that cannot be read, so that no query reads the stored rows of
/// an older state in silence.
fn shut(conn: &Connection) -> Result<()> {
    let names: Vec<String> = conn
        .prepare("SELECT name FROM main.sqlite_master WHERE type = 'table'")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for name in names.iter().filter(|n| !COVERED.contains(&n.as_str())) {
        conn.execute_batch(&format!(
            "CREATE TEMP VIEW {} AS SELECT * FROM main.\"a table that no hook's view covers\";",
            quoted(name)
        ))?;
    }
    Ok(())
}
