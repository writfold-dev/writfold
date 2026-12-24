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

const JUNK: [u8; 64] = [0xd9; 64];

fn journal_of(file: &Path) -> PathBuf {
    PathBuf::from(format!("{}-journal", file.display()))
}

/// A dead writer's journal is undone under a lock that readers hold off.
/// A hook waits for that lock as briefly as for any other (#1282): it
/// says the index is busy, leaves the journal, and reads once the reader
/// is gone.
#[test]
fn a_hook_waits_briefly_for_the_lock_that_undoes_a_dead_writers_journal() -> TestResult {
    use writfold_kb::index::busy;
    let (w, file) = built()?;
    let reader = Connection::open(&file)?;
    reader.execute_batch("BEGIN")?;
    reader.query_row("SELECT count(*) FROM meta", [], |r| r.get::<_, i64>(0))?;
    std::fs::write(journal_of(&file), JUNK)?;
    let started = std::time::Instant::now();
    let met = busy::peek(&file).err().ok_or("read past a reader")?;
    let waited = started.elapsed();
    assert!(busy::is_busy(&met), "{met:?}");
    assert!(
        waited >= busy::BRIEF_WAIT / 2 && waited < Duration::from_secs(3),
        "{waited:?}"
    );
    assert!(journal_of(&file).exists(), "undone without the lock");
    let ws = discover(None, &w.kb)?;
    let said = writfold_kb::index::peek(ws.repo.as_ref().ok_or("no repository")?);
    let said = busy::why(&said.err().ok_or("read past a reader")?);
    assert_eq!(said, "the index is busy (another process is writing it)");
    reader.execute_batch("ROLLBACK")?;
    busy::peek(&file)?;
    assert!(!journal_of(&file).exists(), "the journal was left");
    Ok(())
}

/// The journal of a writer that died in the middle of a transaction of
/// 16 MB, as SQLite wrote it: a hook's read undoes it within the time a
/// hook waits for a lock, and reads the index as it was.
#[test]
fn a_hook_undoes_a_dead_writers_large_transaction_in_its_time() -> TestResult {
    let w = world(&[])?;
    let (live, dead) = (w.base.join("live.sqlite"), w.base.join("dead.sqlite"));
    let writer = Connection::open(&live)?;
    writer.execute_batch(
        "PRAGMA synchronous = OFF; PRAGMA cache_size = 20;
         CREATE TABLE meta(key INTEGER PRIMARY KEY, value);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 16000)
         INSERT INTO meta SELECT i, printf('%0999d', i) FROM n;
         BEGIN; UPDATE meta SET value = printf('%0999d', key + 1)",
    )?;
    std::fs::copy(&live, &dead)?;
    std::fs::copy(journal_of(&live), journal_of(&dead))?;
    std::fs::copy(&live, w.base.join("alone.sqlite"))?;
    writer.execute_batch("ROLLBACK")?;
    assert!(std::fs::metadata(journal_of(&dead))?.len() > 8 << 20);
    let sum = |conn: &Connection| {
        conn.query_row("SELECT sum(CAST(value AS INTEGER)) FROM meta", [], |r| {
            r.get::<_, i64>(0)
        })
    };
    let was = sum(&writer)?;
    let alone = Connection::open(w.base.join("alone.sqlite")).and_then(|conn| sum(&conn));
    assert_ne!(alone.ok(), Some(was), "the journal had nothing to undo");
    let started = std::time::Instant::now();
    let hook = writfold_kb::index::busy::peek(&dead)?;
    let took = started.elapsed();
    assert_eq!(sum(&hook)?, was);
    assert!(!journal_of(&dead).exists(), "the journal was left");
    assert!(took < Duration::from_secs(3), "{took:?}");
    eprintln!("undone in {took:?}");
    Ok(())
}

/// Restores what a test made read-only, also when the test fails.
struct ReadOnly(Vec<(PathBuf, u32)>);

impl ReadOnly {
    fn set(&mut self, path: &Path, mode: u32) -> TestResult {
        use std::os::unix::fs::PermissionsExt;
        self.0
            .push((path.to_owned(), std::fs::metadata(path)?.mode()));
        Ok(std::fs::set_permissions(
            path,
            std::fs::Permissions::from_mode(mode),
        )?)
    }
}

impl Drop for ReadOnly {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        for (path, mode) in self.0.iter().rev() {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(*mode));
        }
    }
}

/// A hook that may not write the index reads it all the same. Beside a
/// dead writer's journal, which it cannot undo there, it says that the
/// index could not be read, as it always did: the hook does not fail,
/// and the index and the journal are left as they are. So too where the
/// file can be written and its directory cannot.
#[test]
fn a_hook_that_may_not_write_the_index_reads_it_or_says_it_could_not() -> TestResult {
    use writfold_kb::index::busy;
    let (w, file) = built()?;
    let dir = file.parent().ok_or("no directory")?.to_owned();
    for whole_directory in [false, true] {
        let mut read_only = ReadOnly(Vec::new());
        read_only.set(&file, 0o444)?;
        if std::fs::File::options().write(true).open(&file).is_ok() {
            // Permissions do not hold this user (root): nothing to test.
            return Ok(());
        }
        busy::peek(&file)?;
        assert!(!session_start(&w)?.contains("could not be read"));
        if whole_directory {
            read_only.set(&file, 0o644)?;
        }
        std::fs::write(journal_of(&file), JUNK)?;
        if whole_directory {
            read_only.set(&dir, 0o555)?;
        }
        let before = std::fs::read(&file)?;
        let met = busy::peek(&file).err().ok_or("read past a journal")?;
        assert!(!busy::is_busy(&met) && !busy::unusable(&met), "{met:?}");
        assert_eq!(busy::why(&met.into()), "the index could not be read");
        let start = session_start(&w)?;
        let said = "Citations: not looked at, the index could not be read: `writfold kb stale --cached` to look";
        assert!(start.contains(said), "{start}");
        assert_eq!(std::fs::read(&file)?, before, "the index was changed");
        assert_eq!(std::fs::read(journal_of(&file))?, JUNK);
        drop(read_only);
        busy::peek(&file)?;
        assert!(!journal_of(&file).exists(), "the journal was left");
    }
    Ok(())
}
