//! A guard hook's view over a sibling work tree's index, in a work tree
//! that has none (#1357, `spec/KbSiblingView.tla`): what it shows is what
//! a build of this tree holds, a file only the sibling has is not in it,
//! and nothing is written to either index.
mod support;

use rusqlite::Connection;
use rusqlite::types::Value;
use std::cell::Cell;
use std::time::Duration;
use support::sibling::{Two, append, commit, main_only};
use support::{NOW, TestResult, git};
use writfold_kb::Verb;
use writfold_kb::hook::{HookEnv, run as hook};
use writfold_kb::index::lens::{Probe, Unseen};
use writfold_kb::index::schema::CANONICAL;
use writfold_kb::index::wait::Whole;
use writfold_kb::index::{self, Opened};
use writfold_kb::workspace::GitTool;

const COVERED: [&str; 8] = [
    "files",
    "claims",
    "claim_aliases",
    "records",
    "aliases",
    "dups",
    "sections",
    "citations",
];
const RUN: &str = "runs/run-20261201T000000Z-aaaaaa";

/// What a hook of the guard in the second tree gets for a view.
fn sight(two: &Two, probe: Probe<'_>) -> TestResult<Result<Opened, Unseen>> {
    let mut ws = two.workspace()?;
    ws.hook = true;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let held = Whole::begin(Some(Duration::from_secs(60)));
    let sight = index::lens::open(&ws, &git, (true, index::lens::BYTES), probe);
    drop(held);
    Ok(sight)
}

fn rows(conn: &Connection, select: &str) -> TestResult<Vec<Vec<Value>>> {
    let mut statement = conn.prepare(select)?;
    let width = statement.column_count();
    let mut read = statement.query([])?;
    let mut found = Vec::new();
    while let Some(row) = read.next()? {
        let values: rusqlite::Result<Vec<Value>> = (0..width).map(|c| row.get(c)).collect();
        found.push(values?);
    }
    Ok(found)
}

/// Every table of the view against a build of the second tree as it is.
fn equal(two: &Two, opened: &Opened) -> TestResult {
    let ws = two.workspace()?;
    let repo = ws.repo.as_ref().ok_or("under Git")?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let snapshot = index::observe(&ws, repo, &git)?;
    let file = two.w.base.join("rebuilt.sqlite");
    let inputs = index::inputs(&ws.root, index::listed(repo, &git)?);
    index::build_file(&file, inputs, &snapshot)?;
    let built = Connection::open(file)?;
    for (table, select, _) in CANONICAL {
        if COVERED.contains(&table) {
            assert_eq!(
                rows(&opened.conn, select)?,
                rows(&built, select)?,
                "{table}"
            );
        }
    }
    assert_eq!(opened.pin, snapshot.pin);
    Ok(())
}

fn run_in(root: &std::path::Path) -> TestResult {
    let dir = root.join(RUN);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join("manifest.json"),
        "{\"schema\":\"writfold-run/1\",\"id\":\"run-20261201T000000Z-aaaaaa\",\
         \"project\":\"harbor\",\"state\":\"open\"}\n",
    )?;
    Ok(())
}

fn has(opened: &Opened, path: &str) -> TestResult<bool> {
    Ok(opened.conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM files WHERE path = ?1)",
        [path],
        |r| r.get(0),
    )?)
}

/// A run that only the sibling has, a file it has and this tree removed,
/// one only this tree has, and one this tree changed out of Git's sight:
/// the view holds what a build of this tree holds.
#[test]
fn the_view_shows_this_tree_and_nothing_of_the_siblings_alone() -> TestResult {
    let two = main_only()?;
    two.add("HEAD")?;
    // Only the sibling: a run, in its index and uncommitted.
    run_in(&two.w.kb)?;
    two.w.run(&two.w.request(Verb::IndexStatus))?;
    std::fs::write(two.tree.join("harbor/only-here.md"), "# Only here\n")?;
    let hidden = "harbor/STATUS.md";
    git(&two.tree, &["update-index", "--assume-unchanged", hidden])?;
    append(&two.tree, hidden, "\nOut of Git's sight.\n")?;
    let before = std::fs::read(two.w.index()?)?;
    let opened = sight(&two, &|_| Ok(()))?.map_err(|e| format!("{e:?}"))?;
    let manifest = format!("{RUN}/manifest.json");
    assert!(!has(&opened, &manifest)?, "a file only the sibling has");
    let runs: i64 = opened.conn.query_row(
        "SELECT count(*) FROM records WHERE id = 'run-20261201T000000Z-aaaaaa'",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(runs, 0);
    assert!(has(&opened, "harbor/only-here.md")?);
    equal(&two, &opened)?;
    drop(opened);
    assert_eq!(
        two.names(),
        Vec::<String>::new(),
        "something was written here"
    );
    assert_eq!(std::fs::read(two.w.index()?)?, before);

    // A file the sibling has and this tree does not.
    std::fs::remove_file(two.tree.join(hidden))?;
    let opened = sight(&two, &|_| Ok(()))?.map_err(|e| format!("{e:?}"))?;
    assert!(!has(&opened, hidden)?);
    equal(&two, &opened)
}

/// The sibling's file is replaced or removed while the hook reads: it
/// looks again, and never decides from a file that is no longer the index.
#[test]
fn a_sibling_that_changes_meanwhile_is_read_again() -> TestResult {
    let two = main_only()?;
    two.add("HEAD")?;
    let first = two.w.index()?;
    let once = Cell::new(false);
    let rebuild = |step: &str| {
        if step == "viewed" && !once.replace(true) {
            let made = two.w.run(&two.w.request(Verb::IndexRebuild));
            assert!(made.is_ok_and(|(_, exit)| exit == 0));
        }
        Ok(())
    };
    let opened = sight(&two, &rebuild)?.map_err(|e| format!("{e:?}"))?;
    let now = two.w.index()?;
    assert_ne!(now, first);
    assert_eq!(opened.file.as_deref(), Some(now.as_path()));
    equal(&two, &opened)?;
    drop(opened);

    let removed = |step: &str| {
        if step == "viewed" {
            let _ = std::fs::remove_file(&now);
        }
        Ok(())
    };
    let gone = sight(&two, &removed)?.err().ok_or("no view")?;
    assert_eq!(gone, Unseen::Unasked);
    assert_eq!(two.names(), Vec::<String>::new());
    Ok(())
}

/// A try that outlasts its time is noted for this sibling's file, and not
/// made again; a new file is tried, and an index here removes the note.
#[test]
fn a_slow_try_is_made_once_for_each_file() -> TestResult {
    let two = main_only()?;
    two.add("HEAD")?;
    let slow = |step: &str| {
        if step == "compared" {
            std::thread::sleep(Duration::from_millis(1100));
        }
        Ok(())
    };
    assert_eq!(sight(&two, &slow)?.err(), Some(Unseen::Slow));
    assert_eq!(two.names(), ["sibling-view-slow"]);
    assert_eq!(sight(&two, &|_| Ok(()))?.err(), Some(Unseen::Tried));
    two.w.run(&two.w.request(Verb::IndexRebuild))?;
    assert!(sight(&two, &|_| Ok(()))?.is_ok(), "a new file is tried");
    assert_eq!(sight(&two, &slow)?.err(), Some(Unseen::Slow));
    let (text, exit) = two.run(Verb::IndexStatus)?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        !two.names().iter().any(|n| n == "sibling-view-slow"),
        "{:?}",
        two.names()
    );
    commit(&two.tree, "nothing to say").ok();
    two.equal()
}

/// The guard's hook in the new tree decides: a current run that only the
/// sibling's index knows is not a run here.
#[test]
fn a_guard_decides_from_the_view_and_not_from_the_siblings_runs() -> TestResult {
    let two = main_only()?;
    two.add("HEAD")?;
    run_in(&two.w.kb)?;
    two.w.run(&two.w.request(Verb::IndexStatus))?;
    let rule = two.tree.join(".writfold/guards/shell.toml");
    std::fs::create_dir_all(rule.parent().ok_or("a directory")?)?;
    std::fs::write(
        rule,
        "schema = \"writfold-guard-rule/1\"\nid = \"shell\"\nevent = \"pre-tool-use\"\n\
         tools = [\"Bash\"]\nrequire = [\"run.current\"]\naction = \"deny\"\n\
         description = \"a shell only in a run\"\n",
    )?;
    let pointer = two.w.kb.join(".git/worktrees/second/writfold/current-run");
    std::fs::create_dir_all(pointer.parent().ok_or("a directory")?)?;
    std::fs::write(&pointer, "run-20261201T000000Z-aaaaaa\n")?;
    let call = || {
        let input = serde_json::json!({"session_id": "s1",
            "cwd": two.w.code.display().to_string(), "hook_event_name": "PreToolUse",
            "tool_name": "Bash", "tool_input": {"command": "true"}});
        let env = HookEnv {
            home: None,
            kb: Some(two.tree.clone()),
            cwd: two.w.base.clone(),
            now: Some(NOW),
        };
        hook("pre-tool-use", &input.to_string(), &env).stdout
    };
    let said = call();
    assert!(said.contains("deny"), "{said}");
    assert!(said.contains("not a run in the KB"), "{said}");
    // With the run in this tree too, the same call passes.
    run_in(&two.tree)?;
    let said = call();
    assert!(!said.contains("deny"), "{said}");
    assert!(!two.names().iter().any(|n| n.ends_with(".current")));
    Ok(())
}
