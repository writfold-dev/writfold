//! Git can be told to leave a tracked file out of `git status`
//! (`update-index --assume-unchanged`, `--skip-worktree`). A gate's command
//! runs on the file as it is, so the subject takes the file's own bytes
//! for such a path in scope: a receipt taken before the edit goes stale,
//! and a run on such a tree is `unknown` and names the path and the
//! command that shows it again. A file sparse checkout left out is as
//! committed. The tree HEAD has is read from the index and the status of
//! one look, so the digest is of the work tree wherever HEAD and the index
//! stand.
mod support;

use std::path::Path;
use support::{NOW, TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn define(dir: &Path, scope: &str) -> TestResult {
    let gates = dir.join(".writfold/gates");
    std::fs::create_dir_all(&gates)?;
    let text = format!(
        "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 60\nscope = [\"{scope}\"]\n"
    );
    std::fs::write(gates.join("unit.toml"), text)?;
    Ok(())
}

fn gate(w: &World, verb: GateVerb, at: i64) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Gate(verb));
    request.now = Some(at);
    w.run(&request)
}

fn run(w: &World, at: i64) -> TestResult<String> {
    let verb = GateVerb::Run {
        id: "unit".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        record: None,
        base: None,
    };
    Ok(gate(w, verb, at)?.0)
}

fn status(w: &World) -> TestResult<String> {
    let verb = GateVerb::Status {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    Ok(gate(w, verb, NOW + 3600)?.0)
}

/// The state `gate status` gives the gate.
fn state(w: &World) -> TestResult<String> {
    let text = status(w)?;
    let prefix = "gate unit [";
    let line = (text.lines().find(|l| l.starts_with(prefix)))
        .ok_or(format!("no row for the gate:\n{text}"))?;
    let word = line[prefix.len()..].split(']').next();
    Ok(word.unwrap_or_default().to_owned())
}

fn commit_all(dir: &Path, message: &str) -> TestResult {
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", message])?;
    Ok(())
}

/// A world with the gate over `scope`, and three files in the code.
fn files(scope: &str) -> TestResult<World> {
    let w = world(&[])?;
    define(&w.kb, scope)?;
    for name in ["a.txt", "b.txt", "c.txt"] {
        std::fs::write(w.code.join(name), format!("{name} as committed\n"))?;
    }
    commit_all(&w.code, "three files")?;
    Ok(w)
}

fn satisfied(w: &World, at: i64) -> TestResult {
    let text = run(w, at)?;
    if state(w)? != "satisfied" {
        return Err(format!("the gate did not pass:\n{text}").into());
    }
    Ok(())
}

/// The scope digest of the newest receipt.
fn scope_of_newest(w: &World) -> TestResult<String> {
    let dir = w.kb.join(format!("runs/{RUN}/gates"));
    let mut files: Vec<_> = (std::fs::read_dir(dir)?.flatten())
        .map(|entry| entry.path())
        .collect();
    files.sort();
    let newest = files.pop().ok_or("no receipt")?;
    let receipt: serde_json::Value = serde_json::from_slice(&std::fs::read(newest)?)?;
    Ok(receipt["subject"]["scope"]
        .as_str()
        .ok_or("no scope")?
        .to_owned())
}

#[test]
fn a_file_hidden_from_status_that_changed_turns_a_receipt_stale() -> TestResult {
    for mark in ["--assume-unchanged", "--skip-worktree"] {
        let w = files("**")?;
        satisfied(&w, NOW)?;
        git(&w.code, &["update-index", mark, "a.txt"])?;
        assert_eq!(state(&w)?, "satisfied", "{mark}: marked and not changed");
        std::fs::write(w.code.join("a.txt"), "other bytes\n")?;
        assert_eq!(git(&w.code, &["status", "--porcelain"])?, "", "{mark}");
        let text = status(&w)?;
        assert!(text.contains("gate unit [stale]"), "{mark}: {text}");
        assert!(text.contains("a.txt"), "{mark}: the path is named: {text}");
        // As it was, it is the tree the receipt was taken on.
        std::fs::write(w.code.join("a.txt"), "a.txt as committed\n")?;
        assert_eq!(state(&w)?, "satisfied", "{mark}: as committed again");
    }
    Ok(())
}

#[test]
fn a_run_on_a_hidden_change_is_unknown_and_names_the_path_and_the_way_on() -> TestResult {
    for (mark, off) in [
        ("--assume-unchanged", "--no-assume-unchanged"),
        ("--skip-worktree", "--no-skip-worktree"),
    ] {
        let w = files("**")?;
        git(&w.code, &["update-index", mark, "a.txt"])?;
        std::fs::write(w.code.join("a.txt"), "other bytes\n")?;
        let said = run(&w, NOW)?;
        assert_eq!(state(&w)?, "unknown", "{mark}: {said}");
        let way = format!("git update-index {off} a.txt");
        assert!(
            said.contains("a.txt is hidden from git status") && said.contains(&way),
            "{mark}: {said}"
        );
        assert!(!said.contains("b.txt"), "{mark}: {said}");
        // The digest is of the file's own bytes: with the mark off, the
        // same tree gives the same one, and the run passes.
        let hidden = scope_of_newest(&w)?;
        git(&w.code, &["update-index", off, "a.txt"])?;
        let said = run(&w, NOW + 60)?;
        assert_eq!(state(&w)?, "satisfied", "{mark}: {said}");
        assert!(!said.contains("hidden"), "{mark}: {said}");
        assert_eq!(scope_of_newest(&w)?, hidden, "{mark}");
    }
    Ok(())
}

#[test]
fn a_hidden_path_outside_the_scope_or_not_changed_says_nothing() -> TestResult {
    let w = files("a.txt")?;
    git(&w.code, &["update-index", "--assume-unchanged", "b.txt"])?;
    std::fs::write(w.code.join("b.txt"), "a local setting\n")?;
    git(&w.code, &["update-index", "--assume-unchanged", "a.txt"])?;
    let said = run(&w, NOW)?;
    assert_eq!(state(&w)?, "satisfied", "{said}");
    assert!(!said.contains("hidden"), "{said}");
    // A look at more than one gate's scope holds the hidden path, and
    // only a scope that has it is told.
    let tool = writfold_kb::workspace::GitTool::locate()?;
    let subject = writfold_kb::gate::subject::Subject {
        top: w.code.clone(),
        git_dir: w.code.join(".git"),
        name: "demo-service".into(),
    };
    let all = writfold_kb::gate::subject::snapshot(&tool.admit()?, &subject, &|_| true)?;
    assert!(all.hides(&["b.txt"]) && all.hides(&["**"]));
    assert!(!all.hides(&["a.txt"]) && !all.hides(&["c.txt"]));
    assert_eq!(all.uncovered(&subject, &["a.txt"]), Vec::<String>::new());
    assert_eq!(all.uncovered(&subject, &["b.txt"]).len(), 1);
    // A look for one gate's scope does not look at the others' paths.
    let wanted = |path: &str| path == "a.txt";
    let narrow = writfold_kb::gate::subject::snapshot(&tool.admit()?, &subject, &wanted)?;
    assert_eq!(narrow.dirty(), [], "b.txt is not looked at");
    // Many are named by three and a count.
    for name in ["d.txt", "e.txt"] {
        std::fs::write(w.code.join(name), "as committed\n")?;
    }
    commit_all(&w.code, "two more")?;
    for name in ["a.txt", "c.txt", "d.txt", "e.txt"] {
        git(&w.code, &["update-index", "--skip-worktree", name])?;
        std::fs::write(w.code.join(name), "behind the mark\n")?;
    }
    let all = writfold_kb::gate::subject::snapshot(&tool.admit()?, &subject, &|_| true)?;
    let notes = all.uncovered(&subject, &["**"]);
    assert_eq!(notes.len(), 4, "{notes:?}");
    assert!(
        notes[3].starts_with("2 more paths in scope are hidden"),
        "{notes:?}"
    );
    Ok(())
}

#[test]
fn a_hidden_change_on_top_of_a_staged_one_is_unknown_too() -> TestResult {
    let w = files("**")?;
    std::fs::write(w.code.join("a.txt"), "staged\n")?;
    git(&w.code, &["add", "a.txt"])?;
    git(&w.code, &["update-index", "--assume-unchanged", "a.txt"])?;
    // Listed for what is staged, and as the index holds it: nothing hidden.
    let said = run(&w, NOW)?;
    assert_eq!(state(&w)?, "satisfied", "{said}");
    assert!(!said.contains("hidden"), "{said}");
    std::fs::write(w.code.join("a.txt"), "changed behind the mark\n")?;
    let status = git(&w.code, &["status", "--porcelain"])?;
    assert_eq!(status, "M  a.txt", "only the staged change is shown");
    assert_eq!(state(&w)?, "stale");
    let said = run(&w, NOW + 60)?;
    assert_eq!(state(&w)?, "unknown", "{said}");
    assert!(said.contains("a.txt is hidden from git status"), "{said}");
    // Deleted behind the mark, it is deleted: only a path left alone
    // (`skip-worktree`) with no file is as the index holds it.
    std::fs::remove_file(w.code.join("a.txt"))?;
    let said = run(&w, NOW + 120)?;
    assert_eq!(state(&w)?, "unknown", "{said}");
    let hidden = scope_of_newest(&w)?;
    git(&w.code, &["update-index", "--no-assume-unchanged", "a.txt"])?;
    assert_eq!(git(&w.code, &["status", "--porcelain"])?, "MD a.txt");
    satisfied(&w, NOW + 180)?;
    assert_eq!(scope_of_newest(&w)?, hidden, "the same tree, shown");
    Ok(())
}

#[test]
fn a_file_sparse_checkout_left_out_is_as_committed_and_a_hidden_one_deleted_is_not() -> TestResult {
    let w = files("**")?;
    satisfied(&w, NOW)?;
    git(&w.code, &["update-index", "--skip-worktree", "a.txt"])?;
    std::fs::remove_file(w.code.join("a.txt"))?;
    assert_eq!(state(&w)?, "satisfied", "left out, as sparse checkout does");
    let said = run(&w, NOW + 60)?;
    assert!(!said.contains("hidden"), "{said}");
    git(&w.code, &["update-index", "--assume-unchanged", "b.txt"])?;
    std::fs::remove_file(w.code.join("b.txt"))?;
    assert_eq!(state(&w)?, "stale", "deleted behind the mark");
    let said = run(&w, NOW + 120)?;
    assert!(
        said.contains("b.txt is hidden from git status") && state(&w)? == "unknown",
        "{said}"
    );
    Ok(())
}

#[test]
fn a_hidden_files_bit_and_kind_count_as_its_bytes_do() -> TestResult {
    use std::os::unix::fs::PermissionsExt as _;
    let w = files("**")?;
    satisfied(&w, NOW)?;
    git(&w.code, &["update-index", "--assume-unchanged", "a.txt"])?;
    git(&w.code, &["update-index", "--assume-unchanged", "b.txt"])?;
    std::fs::set_permissions(w.code.join("a.txt"), std::fs::Permissions::from_mode(0o755))?;
    assert_eq!(state(&w)?, "stale", "made executable behind the mark");
    std::fs::set_permissions(w.code.join("a.txt"), std::fs::Permissions::from_mode(0o644))?;
    assert_eq!(state(&w)?, "satisfied", "as committed again");
    std::fs::remove_file(w.code.join("b.txt"))?;
    std::os::unix::fs::symlink("a.txt", w.code.join("b.txt"))?;
    assert_eq!(state(&w)?, "stale", "a link behind the mark");
    Ok(())
}

#[test]
fn the_digest_is_of_the_work_tree_wherever_head_and_the_index_stand() -> TestResult {
    use std::os::unix::fs::PermissionsExt as _;
    let w = files("**")?;
    // A second commit that deletes, changes, adds, sets a bit and turns a
    // file into a link.
    std::fs::write(w.code.join("kept.sh"), "#!/bin/sh\n")?;
    std::fs::write(w.code.join("turned"), "a file\n")?;
    commit_all(&w.code, "before")?;
    std::fs::remove_file(w.code.join("a.txt"))?;
    std::fs::write(w.code.join("b.txt"), "b.txt changed\n")?;
    std::fs::write(w.code.join("new.txt"), "new\n")?;
    std::fs::set_permissions(
        w.code.join("kept.sh"),
        std::fs::Permissions::from_mode(0o755),
    )?;
    std::fs::remove_file(w.code.join("turned"))?;
    std::os::unix::fs::symlink("b.txt", w.code.join("turned"))?;
    commit_all(&w.code, "after")?;
    satisfied(&w, NOW)?;
    let tip = git(&w.code, &["rev-parse", "HEAD"])?;
    let tip = tip.trim();
    // The same files, with HEAD and the index moved under them.
    let moves: [(&str, &[&[&str]]); 6] = [
        (
            "all staged on the commit before",
            &[&["reset", "-q", "--soft", "HEAD~1"]],
        ),
        (
            "nothing staged on the commit before",
            &[&["reset", "-q", "--mixed", "HEAD~1"]],
        ),
        (
            "some staged on the commit before",
            &[
                &["reset", "-q", "--mixed", "HEAD~1"],
                &["add", "b.txt", "turned"],
            ],
        ),
        (
            "taken out of the index and left in the tree",
            &[&["rm", "-q", "--cached", "c.txt", "turned"]],
        ),
        (
            "to be added, on the first commit",
            &[
                &["reset", "-q", "--mixed", "HEAD~2"],
                &["add", "-N", "new.txt", "kept.sh"],
            ],
        ),
        (
            "hidden and as committed",
            &[&["update-index", "--assume-unchanged", "b.txt"]],
        ),
    ];
    for (name, steps) in moves {
        for step in steps {
            git(&w.code, step)?;
        }
        assert_eq!(state(&w)?, "satisfied", "{name}");
        git(&w.code, &["update-index", "--no-assume-unchanged", "b.txt"])?;
        git(&w.code, &["reset", "-q", "--soft", tip])?;
        git(&w.code, &["reset", "-q", "--mixed", tip])?;
        assert_eq!(git(&w.code, &["status", "--porcelain"])?, "", "{name}");
    }
    Ok(())
}

#[test]
fn in_a_merge_that_is_not_finished_the_digest_is_still_of_the_work_tree() -> TestResult {
    let w = files("**")?;
    git(&w.code, &["checkout", "-q", "-b", "theirs"])?;
    std::fs::write(w.code.join("a.txt"), "theirs\n")?;
    commit_all(&w.code, "theirs")?;
    git(&w.code, &["checkout", "-q", "-"])?;
    std::fs::write(w.code.join("a.txt"), "ours\n")?;
    std::fs::write(w.code.join("b.txt"), "ours too\n")?;
    commit_all(&w.code, "ours")?;
    let stopped = git(&w.code, &["merge", "-q", "theirs"]).is_err();
    assert!(stopped, "the merge was to stop on a.txt");
    // Settled in the file and not yet in the index.
    std::fs::write(w.code.join("a.txt"), "both\n")?;
    satisfied(&w, NOW)?;
    git(&w.code, &["add", "a.txt"])?;
    assert_eq!(state(&w)?, "satisfied", "settled in the index too");
    git(&w.code, &["commit", "-q", "-m", "merged"])?;
    assert_eq!(state(&w)?, "satisfied", "committed");
    Ok(())
}

#[test]
fn where_git_does_not_trust_the_file_system_a_hidden_files_index_mode_counts() -> TestResult {
    use std::os::unix::fs::PermissionsExt as _;
    let w = files("**")?;
    std::os::unix::fs::symlink("a.txt", w.code.join("l"))?;
    let mode = |name: &str, bits| {
        std::fs::set_permissions(w.code.join(name), std::fs::Permissions::from_mode(bits))
    };
    mode("b.txt", 0o755)?;
    commit_all(&w.code, "a link and a program")?;
    satisfied(&w, NOW)?;
    let hide = ["update-index", "--assume-unchanged", "a.txt", "b.txt", "l"];
    git(&w.code, &hide)?;
    // Marked and as committed, a link too: nothing to say.
    let said = run(&w, NOW + 30)?;
    assert_eq!(state(&w)?, "satisfied", "{said}");
    assert!(!said.contains("hidden"), "{said}");
    // A drive with no executable bit shows every file with it, or
    // without: what the index holds stands either way.
    git(&w.code, &["config", "core.fileMode", "false"])?;
    mode("a.txt", 0o755)?;
    assert_eq!(state(&w)?, "satisfied", "a bit that is not trusted");
    mode("b.txt", 0o644)?;
    assert_eq!(state(&w)?, "satisfied", "a missing bit that is not trusted");
    // A drive with no links holds a link as a file of its text.
    git(&w.code, &["config", "core.symlinks", "false"])?;
    std::fs::remove_file(w.code.join("l"))?;
    std::fs::write(w.code.join("l"), "a.txt")?;
    assert_eq!(state(&w)?, "satisfied", "the same link, as a file");
    std::fs::write(w.code.join("l"), "b.txt")?;
    assert_eq!(state(&w)?, "stale", "the link's text changed");
    Ok(())
}

#[test]
fn a_path_taken_out_of_the_index_and_left_in_the_tree_counts_once() -> TestResult {
    let w = files("**")?;
    git(&w.code, &["rm", "-q", "--cached", "a.txt"])?;
    let said = run(&w, NOW)?;
    assert_eq!(state(&w)?, "satisfied", "{said}");
    // Git's status lists it twice: deleted from the index, and untracked.
    let status = git(&w.code, &["status", "--porcelain"])?;
    assert_eq!(status.matches("a.txt").count(), 2, "{status}");
    assert!(said.contains("+dirty:1 scope="), "{said}");
    Ok(())
}

/// The state a walk of the index found (#1562): a path marked to be added
/// is in the index and not in HEAD, Git's comparison of the two leaves it
/// out, and a mark keeps its file out of the status too.
#[test]
fn a_file_marked_to_be_added_and_hidden_is_in_the_digest_as_an_untracked_one_is() -> TestResult {
    for (mark, text) in [
        ("--skip-worktree", ""),
        ("--assume-unchanged", ""),
        ("--skip-worktree", "some text\n"),
    ] {
        let w = files("**")?;
        std::fs::write(w.code.join("new.txt"), text)?;
        satisfied(&w, NOW)?;
        let untracked = scope_of_newest(&w)?;
        git(&w.code, &["add", "-N", "new.txt"])?;
        git(&w.code, &["update-index", mark, "new.txt"])?;
        let told = git(&w.code, &["status", "--porcelain"])?;
        assert_eq!(told, "", "{mark}: the status shows nothing");
        assert_eq!(state(&w)?, "satisfied", "{mark} {text:?}: the same files");
        // No status and no commit shows the file: a run says so.
        let said = run(&w, NOW + 60)?;
        assert_eq!(state(&w)?, "unknown", "{mark} {text:?}: {said}");
        assert!(said.contains("new.txt is hidden from git status"), "{said}");
        assert_eq!(scope_of_newest(&w)?, untracked, "{mark} {text:?}");
        // Without the file there is nothing to say.
        std::fs::remove_file(w.code.join("new.txt"))?;
        let gone = if mark == "--skip-worktree" {
            "satisfied"
        } else {
            "unknown"
        };
        let said = run(&w, NOW + 120)?;
        assert_eq!(state(&w)?, gone, "{mark} {text:?}, no file: {said}");
        assert_ne!(
            scope_of_newest(&w)?,
            untracked,
            "{mark} {text:?}: the file is gone"
        );
    }
    Ok(())
}

/// A commit records a path sparse checkout left out as the index holds
/// it, so that is what it is before the commit too.
#[test]
fn a_file_left_out_with_a_staged_change_is_as_the_index_holds_it() -> TestResult {
    let w = files("**")?;
    std::fs::write(w.code.join("a.txt"), "the second text\n")?;
    commit_all(&w.code, "a second text")?;
    git(&w.code, &["update-index", "--skip-worktree", "a.txt"])?;
    std::fs::remove_file(w.code.join("a.txt"))?;
    satisfied(&w, NOW)?;
    // HEAD moves back under the index: the path is listed as staged.
    git(&w.code, &["reset", "-q", "--soft", "HEAD~1"])?;
    let told = git(&w.code, &["status", "--porcelain"])?;
    assert_eq!(told, "M  a.txt", "listed for what is staged");
    assert_eq!(state(&w)?, "satisfied", "the same tree before the commit");
    git(&w.code, &["commit", "-q", "-m", "again"])?;
    assert_eq!(state(&w)?, "satisfied", "and after it");
    Ok(())
}
