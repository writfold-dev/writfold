//! A linked work tree without an index takes over a sibling's by copy and
//! refresh (#1357, `index::takeover`, `index::sibling`): the index it gets
//! equals a rebuild, only the repository's own work trees are looked at,
//! and whatever goes wrong ends in a build or in an error that leaves
//! nothing behind.
mod support;

use rusqlite::Connection;
use std::time::Duration;
use support::sibling::{append, commit, main_only};
use support::{NOW, TestResult, git, indexed};
use writfold_kb::Verb;
use writfold_kb::hook::{HookEnv, run as hook};
use writfold_kb::index::lens::Unseen;
use writfold_kb::index::place::Place;
use writfold_kb::index::wait::Whole;
use writfold_kb::index::{self, sibling};
use writfold_kb::workspace::GitTool;

#[test]
fn a_sibling_at_the_same_commit() -> TestResult {
    let two = main_only()?;
    two.add("HEAD")?;
    two.takes(0)
}

#[test]
fn a_tree_at_another_commit() -> TestResult {
    let two = main_only()?;
    append(&two.w.kb, "harbor/STATUS.md", "\nA later line.\n")?;
    std::fs::write(two.w.kb.join("harbor/later.md"), "# Later\n")?;
    commit(&two.w.kb, "later")?;
    indexed(&two.w)?;
    two.add("HEAD~1")?;
    two.takes(2)
}

#[test]
fn a_sibling_whose_index_holds_uncommitted_files() -> TestResult {
    let two = main_only()?;
    append(&two.w.kb, "harbor/STATUS.md", "\nNot committed.\n")?;
    std::fs::write(two.w.kb.join("harbor/untracked.md"), "# Untracked\n")?;
    indexed(&two.w)?;
    two.add("HEAD")?;
    two.takes(2)
}

#[test]
fn a_sibling_whose_index_is_behind() -> TestResult {
    let two = main_only()?;
    append(&two.w.kb, "harbor/STATUS.md", "\nCommitted after.\n")?;
    commit(&two.w.kb, "after the build")?;
    two.add("HEAD")?;
    two.takes(1)
}

#[test]
fn a_new_tree_with_uncommitted_files() -> TestResult {
    let two = main_only()?;
    two.add("HEAD")?;
    append(&two.tree, "harbor/STATUS.md", "\nOnly here.\n")?;
    std::fs::write(two.tree.join("harbor/mine.md"), "# Mine\n")?;
    std::fs::remove_file(two.tree.join("lantern/README.md"))?;
    two.takes(3)
}

/// Git does not look at this file, so no pin shows that the two trees
/// differ in it: the takeover reads it and derives it.
#[test]
fn a_file_no_pin_shows_is_read_all_the_same() -> TestResult {
    let two = main_only()?;
    two.add("HEAD")?;
    git(
        &two.tree,
        &["update-index", "--assume-unchanged", "harbor/STATUS.md"],
    )?;
    append(&two.tree, "harbor/STATUS.md", "\nUnseen by Git.\n")?;
    assert_eq!(git(&two.tree, &["status", "--porcelain"])?, "");
    two.takes(1)
}

/// The head the sibling's index is at is not a commit here: built as
/// without a sibling.
#[test]
fn a_sibling_at_a_commit_that_is_gone() -> TestResult {
    let two = main_only()?;
    Connection::open(two.w.index()?)?.execute_batch(
        "UPDATE meta SET value = '0123456789012345678901234567890123456789' WHERE key = 'head';
         UPDATE meta SET value = 'gone' WHERE key = 'pin';",
    )?;
    two.add("HEAD")?;
    two.builds()
}

/// A damaged page is copied as it is, met by the first command that reads
/// it, and costs one rebuild, which is said.
#[test]
fn a_damaged_page_in_a_sibling_costs_one_rebuild() -> TestResult {
    let two = main_only()?;
    support::index::damage(&two.w.index()?, "citations")?;
    two.add("HEAD")?;
    let (text, exit) = two.run(Verb::IndexStatus)?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("was damaged"), "{text}");
    assert!(text.contains("index=rebuilt"), "{text}");
    two.equal()
}

/// A pointer that is a link or holds a path, and a file that is a link:
/// none of them is followed, also not to a whole index.
#[test]
fn a_pointer_that_leads_elsewhere_is_not_taken() -> TestResult {
    for case in [
        "a linked pointer",
        "a path",
        "a linked file",
        "a linked directory",
    ] {
        let two = main_only()?;
        let file = two.w.index()?;
        let dir = file.parent().ok_or("a directory")?.to_path_buf();
        let place = Place::beside(&file).ok_or("an index file name")?;
        let elsewhere = two.w.base.join("elsewhere");
        std::fs::create_dir_all(&elsewhere)?;
        let name = file.file_name().ok_or("a name")?;
        let moved = elsewhere.join(name);
        std::fs::rename(&file, &moved)?;
        match case {
            "a linked pointer" => {
                std::fs::rename(&moved, &file)?;
                let kept = elsewhere.join("pointer");
                std::fs::rename(place.pointer(), &kept)?;
                std::os::unix::fs::symlink(kept, place.pointer())?;
            }
            "a path" => std::fs::write(place.pointer(), format!("{}\n", moved.display()))?,
            "a linked file" => std::os::unix::fs::symlink(&moved, &file)?,
            _ => {
                std::fs::rename(&moved, &file)?;
                let away = elsewhere.join("writfold");
                std::fs::rename(&dir, &away)?;
                std::os::unix::fs::symlink(away, &dir)?;
            }
        }
        two.add("HEAD")?;
        let (text, exit) = two.run(Verb::IndexStatus)?;
        assert_eq!(exit, 0, "{case}: {text}");
        assert!(text.contains("[rebuilt]"), "{case}: {text}");
    }
    Ok(())
}

/// Another repository beside this one, with an index of the same KB root
/// and build, is in another common Git directory; and a `commondir` that
/// names one that is not two above is not believed.
#[test]
fn another_repository_is_never_looked_at() -> TestResult {
    let two = main_only()?;
    let other = main_only()?;
    let beside = two.w.base.join("other");
    std::fs::rename(&other.w.kb, &beside)?;
    let file = two.w.index()?;
    let place = Place::beside(&file).ok_or("an index file name")?;
    std::fs::remove_file(place.pointer())?;
    two.add("HEAD")?;
    let git_dir = two.w.kb.join(".git/worktrees/second");
    let head = git(&two.tree, &["rev-parse", "HEAD"])?;
    let new = Place::named(
        &git_dir,
        "",
        index::schema::SCHEMA,
        index::schema::EXTRACTOR,
    )?;
    assert!(sibling::choose(&new, &git_dir, Some(&head)).is_none());
    std::fs::write(
        git_dir.join("commondir"),
        format!("{}\n", beside.join(".git").display()),
    )?;
    assert!(sibling::choose(&new, &git_dir, Some(&head)).is_none());
    Ok(())
}

/// Of two siblings the one at this tree's `HEAD` is taken, though the
/// other was written last.
#[test]
fn the_sibling_at_this_head_is_taken() -> TestResult {
    let two = main_only()?;
    let first = git(&two.w.kb, &["rev-parse", "HEAD"])?;
    let third = two.w.base.join("third");
    append(&two.w.kb, "harbor/STATUS.md", "\nA second commit.\n")?;
    commit(&two.w.kb, "second")?;
    let third_path = third.to_str().ok_or("a UTF-8 path")?;
    git(
        &two.w.kb,
        &["worktree", "add", "-q", "--detach", third_path, &first],
    )?;
    let mut request = two.w.request(Verb::IndexRebuild);
    request.kb = Some(third.clone());
    two.w.run(&request)?;
    indexed(&two.w)?;
    two.add(&first)?;
    let (text, _) = two.run(Verb::IndexStatus)?;
    assert!(
        text.contains("taken from the work tree at <WORLD>/third"),
        "{text}"
    );
    two.equal()
}

/// The copy is the sibling's file as that tree reads it, so damage in the
/// file comes with it. An index of SQLite that disagrees with its table, in
/// a file that is well formed, is found by `index verify`, which puts a
/// rebuild in its place.
#[test]
fn damage_in_a_sibling_comes_with_it_and_index_verify_finds_it() -> TestResult {
    let two = main_only()?;
    let file = two.w.index()?;
    support::index::disagreeing(&file)?;
    two.add("HEAD")?;
    let (text, _) = two.run(Verb::IndexStatus)?;
    assert!(text.contains("taken from the work tree at"), "{text}");
    let (text, exit) = two.run(Verb::IndexVerify)?;
    assert_ne!(exit, 0, "{text}");
    assert!(text.contains("check sqlite-integrity [failed]"), "{text}");
    let (text, exit) = two.run(Verb::IndexVerify)?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("check sqlite-integrity [ok]"), "{text}");
    Ok(())
}

/// A guard hook that cannot decide through a sibling view in a work tree
/// that has a sibling to take names the one command that takes it, and how
/// long that takes; it copies nothing. All guard facts are covered by the
/// hook view (#1394), so a prior timed-out view try puts the sibling in
/// backoff so the hook falls back to opening the index.
#[test]
fn a_guard_hook_names_the_command_that_takes_the_index_over() -> TestResult {
    let two = main_only()?;
    two.add("HEAD")?;
    let mut ws = two.workspace()?;
    ws.hook = true;
    let tool = GitTool::locate()?;
    let git_exec = tool.admit()?;
    let held = Whole::begin(Some(Duration::from_secs(60)));
    let timed = index::lens::open_within(
        &ws,
        &git_exec,
        (true, index::lens::BYTES),
        &|_| Ok(()),
        Duration::ZERO,
    );
    drop(held);
    assert!(matches!(timed, Err(Unseen::Slow)));
    let rule = two.tree.join(".writfold/guards/shell.toml");
    std::fs::create_dir_all(rule.parent().ok_or("a directory")?)?;
    std::fs::write(
        rule,
        "schema = \"writfold-guard-rule/1\"\nid = \"shell\"\nevent = \"pre-tool-use\"\n\
         tools = [\"Bash\"]\nrequire = [\"gates.met\"]\naction = \"deny\"\n\
         description = \"a shell only in a run\"\n",
    )?;
    let input = serde_json::json!({"session_id": "s1", "cwd": two.w.code.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": "Bash",
        "tool_input": {"command": "true"}});
    let env = HookEnv {
        home: None,
        kb: Some(two.tree.clone()),
        cwd: two.w.base.clone(),
        now: Some(NOW),
    };
    let out = hook("pre-tool-use", &input.to_string(), &env);
    let said = "there is no index yet. Run `writfold kb brief` by itself, then try again: that \
                command takes over another work tree's index (";
    assert!(out.stdout.contains(said), "{}", out.stdout);
    assert!(out.stdout.contains("cannot read the KB"), "{}", out.stdout);
    assert!(
        out.stdout
            .contains(") instead of building one, in about 1 s"),
        "{}",
        out.stdout
    );
    assert!(!two.names().iter().any(|n| n.ends_with(".current")));
    Ok(())
}
