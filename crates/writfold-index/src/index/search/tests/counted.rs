//! Counted work (#1235, test 10): what a `find` that misses reads of the
//! index file, in the tiers that read the trigram table and `names`.
use super::super::{substring, typo};
use crate::index::build::Text;
use crate::index::schema::ddl;
use rusqlite::Connection;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Bytes this thread has asked the system to read, page cache or not.
fn read_bytes() -> Result<u64, Box<dyn std::error::Error>> {
    let io = std::fs::read_to_string("/proc/thread-self/io")?;
    let line = io.lines().find_map(|l| l.strip_prefix("rchar: "));
    Ok(line.ok_or("no rchar")?.parse()?)
}

#[test]
fn a_miss_reads_no_body() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("counted-miss")?;
    let file = dir.path().join("index.sqlite");
    let mut conn = Connection::open(&file)?;
    conn.execute_batch(&ddl(true))?;
    let tx = conn.transaction()?;
    for n in 0..300 {
        let body = format!("harbor ledger {n} flush\n").repeat(800);
        Text {
            id: &format!("SYN-{n}"),
            title: Some("A title"),
            summary: None,
            body: &body,
            path: &format!("{n}.md"),
        }
        .insert(&tx, true)?;
    }
    tx.commit()?;
    drop(conn);
    let pages = std::fs::metadata(&file)?.len() / 4096;
    let conn = Connection::open(&file)?;
    let before = read_bytes()?;
    assert!(substring(&conn, "zqxjvk", 50)?.is_empty());
    assert!(typo(&conn, "zqxjvk", 50)?.is_empty());
    let read = read_bytes()?.saturating_sub(before) / 4096;
    println!("read={read} of {pages}");
    assert!(read <= 30, "{read} of {pages}");
    Ok(())
}
