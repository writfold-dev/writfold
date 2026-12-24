//! SQLite's temporary files go beside the index (#1248). The setting is one
//! for the process, so this file holds one test.
mod support;

use rusqlite::Connection;
use support::{TestResult, world};
use writfold_kb::Verb;

#[test]
fn the_sorter_writes_beside_the_index() -> TestResult {
    if std::env::var_os("SQLITE_TMPDIR").is_some() {
        return Ok(());
    }
    let w = world(&[])?;
    w.run(&w.request(Verb::IndexVerify))?;
    let conn = Connection::open_in_memory()?;
    let set: String = conn.query_row("PRAGMA temp_store_directory", [], |r| r.get(0))?;
    let beside = w.kb.join(".git/writfold");
    assert_eq!(std::path::Path::new(&set), beside);
    // A temporary table larger than its cache is a temporary file.
    conn.execute_batch(
        "PRAGMA temp_store = FILE; PRAGMA temp.cache_size = 1; CREATE TEMP TABLE big(x);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 4000)
         INSERT INTO big SELECT zeroblob(1000) FROM n;",
    )?;
    let open = std::fs::read_dir("/proc/self/fd")?
        .filter_map(|entry| std::fs::read_link(entry.ok()?.path()).ok())
        .any(|file| file.starts_with(&beside) && file.to_string_lossy().contains("etilqs_"));
    assert!(open, "no temporary file beside the index");
    Ok(())
}
