//! A busy index is waited for and then said to be busy; it is rebuilt only
//! when it is missing, damaged or another build's.
mod support;

use rusqlite::Connection;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::index::IndexState;
use writfold_kb::session::Session;
use writfold_kb::workspace::{GitTool, discover};

fn built() -> TestResult<(World, PathBuf)> {
    let w = world(&[])?;
    let (text, exit) = w.run(&w.request(Verb::IndexStatus))?;
    assert_eq!(exit, 0, "{text}");
    let found = w.index()?;
    Ok((w, found))
}

fn open(w: &World) -> TestResult<Result<IndexState, String>> {
    let ws = discover(None, &w.kb)?;
    let tool = GitTool::locate()?;
    Ok(Session::open(&ws, Some(&tool), false, NOW)
        .map(|s| s.index)
        .map_err(|e| e.to_string()))
}

/// Hold the index exclusively, on another thread, for this long.
fn held(file: &Path, long: Duration) -> TestResult<std::thread::JoinHandle<()>> {
    let holder = Connection::open(file)?;
    holder.execute_batch("BEGIN EXCLUSIVE")?;
    Ok(std::thread::spawn(move || {
        std::thread::sleep(long);
        drop(holder);
    }))
}

#[test]
fn a_reader_waits_for_a_write_and_rebuilds_nothing() -> TestResult {
    let (w, file) = built()?;
    let before = std::fs::metadata(&file)?.ino();
    let holder = held(&file, Duration::from_millis(1500))?;
    assert_eq!(open(&w)?, Ok(IndexState::Fresh));
    assert_eq!(std::fs::metadata(&file)?.ino(), before);
    holder.join().map_err(|_panic| "the holder failed")?;
    Ok(())
}

#[test]
fn past_the_bound_it_says_busy_and_leaves_the_file() -> TestResult {
    let (w, file) = built()?;
    let before = std::fs::metadata(&file)?.ino();
    let holder = held(&file, Duration::from_secs(13))?;
    let said = open(&w)?.err().ok_or("a busy index gave an answer")?;
    assert!(
        said.starts_with("index: busy: ") && said.contains("10000 ms"),
        "{said}"
    );
    assert_eq!(std::fs::metadata(&file)?.ino(), before);
    holder.join().map_err(|_panic| "the holder failed")?;
    Ok(())
}

#[test]
fn a_damaged_a_foreign_and_a_missing_index_are_rebuilt() -> TestResult {
    let (w, _file) = built()?;
    // Each rebuild has a file of its own: the pointer is read again.
    for sql in [
        "DROP TABLE meta",
        "UPDATE meta SET value = 'writfold-kb-index/0' WHERE key = 'schema'",
    ] {
        Connection::open(w.index()?)?.execute_batch(sql)?;
        assert_eq!(open(&w)?, Ok(IndexState::Rebuilt), "{sql}");
    }
    std::fs::write(
        w.index()?,
        "not a database, whatever its name says\n".repeat(200),
    )?;
    assert_eq!(open(&w)?, Ok(IndexState::Rebuilt));
    std::fs::remove_file(w.index()?)?;
    assert_eq!(open(&w)?, Ok(IndexState::Rebuilt));
    assert_eq!(open(&w)?, Ok(IndexState::Fresh));
    let indexes = std::fs::read_dir(w.kb.join(".git/writfold"))?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "sqlite"))
        .count();
    assert_eq!(indexes, 1, "each unusable file went when it was replaced");
    Ok(())
}

fn session_start(w: &World) -> TestResult<String> {
    let input = serde_json::json!({"session_id": "s-busy", "hook_event_name": "SessionStart",
                                   "source": "startup", "cwd": w.code});
    let env = writfold_kb::hook::HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.kb.clone(),
        now: Some(NOW),
    };
    let out = writfold_kb::hook::run("session-start", &input.to_string(), &env);
    let value: serde_json::Value = serde_json::from_str(&out.stdout)
        .map_err(|e| format!("{e}: {} / {}", out.stdout, out.stderr))?;
    Ok(value["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .ok_or("no additionalContext")?
        .to_owned())
}

#[test]
fn a_hook_says_what_a_busy_index_kept_it_from_reading() -> TestResult {
    let (w, file) = built()?;
    writfold_kb::runs::set_current(&w.kb.join(".git/writfold"), "run-busy")?;
    let holder = held(&file, Duration::from_secs(24))?;
    let started = std::time::Instant::now();
    let start = session_start(&w)?;
    // One 10 s wait, for the brief: the current run is not asked after it.
    assert!(
        started.elapsed() < Duration::from_secs(19),
        "{:?}",
        started.elapsed()
    );
    for said in [
        "Writfold KB brief, current run and plan: not read, the index is busy (another process is writing it): `writfold kb brief` and `writfold kb resume` to look",
        "Citations: not looked at, the index is busy (another process is writing it): `writfold kb stale --cached` to look",
        "Named here: not looked up, the index is busy (another process is writing it): `writfold kb find NAME` to look",
    ] {
        assert!(start.contains(said), "{said}\n{start}");
    }
    let ws = discover(None, &w.kb)?;
    let looked = writfold_kb::hook::prompt::lookup(&ws, &w.code, NOW, "what is HBR-101 about?", 5)
        .ok_or("no lookup")?;
    assert_eq!(looked.done, Vec::<String>::new());
    let looked = looked.context;
    assert!(
        looked.contains("not looked up: HBR-101, the index is busy"),
        "{looked}"
    );
    assert!(!looked.contains("the KB has nothing"), "{looked}");
    holder.join().map_err(|_panic| "the holder failed")?;
    Ok(())
}
