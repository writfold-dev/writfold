//! Readers go on reading while a refresh derives (`index::refresh`,
//! #1246): the refresher keeps the pages it changed in memory
//! and writes the index file only in its commit. With SQLite's default
//! cache a changed file of some megabytes made it write ahead of the
//! commit, and from that first write no other process could read the
//! index until the refresh was done.
mod support;

use rusqlite::{Connection, OpenFlags};
use std::time::Duration;
use support::{TestResult, world};
use writfold_kb::workspace::{GitTool, discover};
use writfold_kb::{Verb, index};

#[test]
fn a_reader_answers_while_a_refresh_of_a_large_file_is_in_flight() -> TestResult {
    let w = world(&[])?;
    w.run(&w.request(Verb::IndexStatus))?;
    let file = std::fs::read_dir(w.kb.join(".git/writfold"))?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "sqlite"))
        .ok_or("no index")?;
    let count = |conn: &Connection| conn.query_row("SELECT count(*) FROM files", [], |r| r.get(0));
    let before: i64 = count(&Connection::open(&file)?)?;
    // Far more changed pages than SQLite's default cache of 2 MiB holds.
    let mut text = String::from("# Large\n\n");
    for n in 0..40_000_u64 {
        text.push_str(&format!("word{n:x} token{} line {n}\n", n * 7919 % 100_003));
    }
    std::fs::write(w.kb.join("harbor/large.md"), text)?;
    let ws = discover(Some(&w.kb), &w.base)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let read = std::cell::RefCell::new(None);
    let opened = index::open_probed(&ws, Some(&git), false, &|step| {
        if step == "derived" {
            // Another process, which does not wait: every change is made
            // and none is committed.
            let other = Connection::open_with_flags(&file, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .and_then(|conn| conn.busy_timeout(Duration::ZERO).map(|()| conn))
                .and_then(|conn| count(&conn));
            *read.borrow_mut() = Some(other.map_err(|e| e.to_string()));
        }
    })?;
    assert_eq!(opened.state, index::IndexState::Refreshed(1));
    let read = read.into_inner().ok_or("the refresh did not derive")?;
    assert_eq!(
        read,
        Ok(before),
        "a reader was shut out, or saw a change, before the commit"
    );
    assert_eq!(count(&opened.conn)?, before + 1);
    drop(opened);
    let (text, exit) = w.run(&w.request(Verb::IndexVerify))?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}
