//! A rebuild or a verify that fails leaves no partial file beside the
//! index, and the index as it was (#1249).
mod support;

use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::session::Session;
use writfold_kb::workspace::{GitTool, discover};

const KB: &str = "WRITFOLD_TEST_FULL_DISK_KB";

fn built() -> TestResult<(World, PathBuf)> {
    let w = world(&[])?;
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{text}");
    let found = std::fs::read_dir(w.kb.join(".git/writfold"))?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "sqlite"))
        .ok_or("no index")?;
    Ok((w, found))
}

fn temporaries(index: &Path) -> TestResult<Vec<String>> {
    let dir = index.parent().ok_or("no directory")?;
    Ok(std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".tmp"))
        .collect())
}

fn rebuild(kb: &Path) -> TestResult<Result<(), String>> {
    let ws = discover(None, kb)?;
    let tool = GitTool::locate()?;
    Ok(Session::open(&ws, Some(&tool), true, NOW)
        .map(|_| ())
        .map_err(|e| e.to_string()))
}

/// The child of the test below: its files may not grow past a limit.
#[test]
fn rebuild_where_the_environment_says() -> TestResult {
    let Some(kb) = std::env::var_os(KB) else {
        return Ok(());
    };
    let said = rebuild(Path::new(&kb))?
        .err()
        .ok_or("the rebuild fitted under the limit")?;
    assert!(said.starts_with("index: "), "{said}");
    Ok(())
}

#[test]
fn a_rebuild_that_runs_out_of_room_leaves_no_file() -> TestResult {
    let (w, index) = built()?;
    let before = std::fs::read(&index)?;
    // 64 blocks of 512 bytes: less than the index's empty tables. With
    // XFSZ ignored the write fails, as it does on a full disk.
    let child = Command::new("sh")
        .args(["-c", "trap '' XFSZ; ulimit -f 64; exec \"$0\" \"$@\""])
        .arg(std::env::current_exe()?)
        .args(["--exact", "rebuild_where_the_environment_says"])
        .env(KB, &w.kb)
        .output()?;
    let said = String::from_utf8_lossy(&child.stdout);
    assert!(
        child.status.success() && said.contains("1 passed"),
        "{said}"
    );
    assert_eq!(temporaries(&index)?, Vec::<String>::new());
    assert!(std::fs::read(&index)? == before, "the index changed");
    Ok(())
}

#[test]
fn a_verify_that_fails_after_its_build_leaves_no_file() -> TestResult {
    let (w, index) = built()?;
    // Still at the pin, so it is copied and rebuilt, and then the
    // comparison has no table to read.
    Connection::open(&index)?.execute_batch("DROP TABLE refs")?;
    let before = std::fs::read(&index)?;
    let (text, exit) = match w.run(&w.request(Verb::IndexVerify)) {
        Ok(answer) => answer,
        Err(error) => (error.to_string(), 1),
    };
    assert!(
        exit != 0 && text.contains("no such table"),
        "{exit}: {text}"
    );
    assert_eq!(temporaries(&index)?, Vec::<String>::new());
    assert!(std::fs::read(&index)? == before, "the index changed");
    Ok(())
}
