//! Sparse checkout leaves files out of the work tree: each is marked
//! `skip-worktree` in the index and has no file. Such a path is what the
//! index holds, so the digest of a full tree is the digest of the sparse
//! one and committing changes nothing. But a gate's command that runs
//! there runs without those files, so a run whose scope reaches a left-out
//! path is `unknown` and says which files to check out. `gate verify` runs
//! in a work tree of its own, which is never sparse.
mod support;

use std::path::Path;
use support::{NOW, TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

/// The gate's command needs `sub/x.txt`, as a build needs its sources.
fn define(dir: &Path, scope: &str) -> TestResult {
    let gates = dir.join(".writfold/gates");
    std::fs::create_dir_all(&gates)?;
    let text = format!(
        "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"test\", \"-f\", \"sub/x.txt\"]\ntimeout_seconds = 60\nscope = [\"{scope}\"]\n"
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

/// A world with the gate over `scope`, and files in the code: one at the
/// top and five in `sub`.
fn files(scope: &str) -> TestResult<World> {
    let w = world(&[])?;
    define(&w.kb, scope)?;
    std::fs::create_dir_all(w.code.join("sub"))?;
    for name in [
        "a.txt",
        "sub/x.txt",
        "sub/y.txt",
        "sub/z.txt",
        "sub/v.txt",
        "sub/w.txt",
    ] {
        std::fs::write(w.code.join(name), format!("{name} as committed\n"))?;
    }
    commit_all(&w.code, "six files")?;
    Ok(w)
}

/// Sparse checkout without the folder `sub`.
fn leave_sub_out(w: &World) -> TestResult {
    git(
        &w.code,
        &["sparse-checkout", "set", "--no-cone", "/*", "!/sub/"],
    )?;
    assert!(!w.code.join("sub/x.txt").exists(), "sub is left out");
    Ok(())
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
fn a_run_whose_scope_reaches_a_left_out_file_is_unknown_and_says_what_to_do() -> TestResult {
    let w = files("**")?;
    satisfied(&w, NOW)?;
    let full = scope_of_newest(&w)?;
    leave_sub_out(&w)?;
    // The receipt of the full tree stands: the commit is the same one.
    assert_eq!(state(&w)?, "satisfied", "looked at from the sparse tree");
    let said = run(&w, NOW + 60)?;
    assert_eq!(state(&w)?, "unknown", "{said}");
    assert_eq!(scope_of_newest(&w)?, full, "the digest is the full tree's");
    for part in [
        "the command did not see 5 files that are not checked out here (sub/v.txt, sub/w.txt, sub/x.txt, ...)",
        "git sparse-checkout add DIR",
        "git update-index --no-skip-worktree PATH",
        "git checkout -- PATH",
        "narrow the gate's scope",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    // A look wider than one gate's scope tells only the scopes it reaches.
    let tool = writfold_kb::workspace::GitTool::locate()?;
    let subject = writfold_kb::gate::subject::Subject {
        top: w.code.clone(),
        git_dir: w.code.join(".git"),
        name: "demo-service".into(),
        kb_runs_prefix: None,
    };
    let all = writfold_kb::gate::subject::snapshot(&tool.admit()?, &subject, &|_| true)?;
    assert!(all.hides(&["sub/**"]) && !all.hides(&["a.txt"]));
    assert_eq!(all.uncovered(&subject, &["a.txt"]), Vec::<String>::new());
    let two = all.uncovered(&subject, &["sub/x.txt", "sub/y.txt"]);
    assert_eq!(two.len(), 1, "{two:?}");
    assert!(two[0].contains("2 files that are not checked out here (sub/x.txt, sub/y.txt)"));
    // Checked out again, the same tree passes.
    git(&w.code, &["sparse-checkout", "disable"])?;
    let said = run(&w, NOW + 120)?;
    assert_eq!(state(&w)?, "satisfied", "{said}");
    assert!(!said.contains("not checked out"), "{said}");
    Ok(())
}

#[test]
fn one_file_left_out_by_hand_is_named_alone() -> TestResult {
    let w = files("**")?;
    satisfied(&w, NOW)?;
    // A file the command does not ask for: it passes without it.
    git(&w.code, &["update-index", "--skip-worktree", "sub/y.txt"])?;
    std::fs::remove_file(w.code.join("sub/y.txt"))?;
    assert_eq!(state(&w)?, "satisfied", "left out, as sparse checkout does");
    let said = run(&w, NOW + 60)?;
    assert!(said.contains("exit=0"), "the command passed: {said}");
    assert_eq!(
        state(&w)?,
        "unknown",
        "a pass is for the tree that was seen"
    );
    let note = "the command did not see 1 file that is not checked out here (sub/y.txt)";
    assert!(said.contains(note) && !said.contains("hidden"), "{said}");
    // Brought back by the two commands the note names.
    let shown = ["update-index", "--no-skip-worktree", "sub/y.txt"];
    git(&w.code, &shown)?;
    git(&w.code, &["checkout", "--", "sub/y.txt"])?;
    satisfied(&w, NOW + 120)
}

#[test]
fn a_gate_whose_scope_lies_in_what_is_checked_out_passes_in_a_sparse_tree() -> TestResult {
    let w = files("a.txt")?;
    // Outside the scope the command may need what it likes: here it fails.
    leave_sub_out(&w)?;
    let said = run(&w, NOW)?;
    assert!(!said.contains("not checked out"), "{said}");
    assert_eq!(state(&w)?, "failed", "the command ran and said no: {said}");
    Ok(())
}

/// A commit records a left-out path as the index holds it, so that is
/// what it is before the commit too; and a run there is `unknown` as well.
#[test]
fn a_file_left_out_with_a_staged_change_is_as_the_index_holds_it() -> TestResult {
    let w = files("**")?;
    std::fs::write(w.code.join("sub/x.txt"), "the second text\n")?;
    commit_all(&w.code, "a second text")?;
    satisfied(&w, NOW)?;
    git(&w.code, &["update-index", "--skip-worktree", "sub/x.txt"])?;
    std::fs::remove_file(w.code.join("sub/x.txt"))?;
    // HEAD moves back under the index: the path is listed as staged.
    git(&w.code, &["reset", "-q", "--soft", "HEAD~1"])?;
    let told = git(&w.code, &["status", "--porcelain"])?;
    assert_eq!(told, "M  sub/x.txt", "listed for what is staged");
    assert_eq!(state(&w)?, "satisfied", "the same tree before the commit");
    let said = run(&w, NOW + 60)?;
    assert_eq!(state(&w)?, "unknown", "{said}");
    assert!(said.contains("did not see 1 file"), "{said}");
    git(&w.code, &["commit", "-q", "-m", "again"])?;
    assert_eq!(scope_of_newest(&w)?.len(), 71, "sha256:<hex>");
    let before = scope_of_newest(&w)?;
    run(&w, NOW + 120)?;
    assert_eq!(scope_of_newest(&w)?, before, "the commit changed no digest");
    Ok(())
}

#[test]
fn verify_runs_in_a_tree_of_its_own_that_is_never_sparse() -> TestResult {
    let w = files("**")?;
    satisfied(&w, NOW)?;
    let dir = w.kb.join(format!("runs/{RUN}/gates"));
    let receipt = (std::fs::read_dir(dir)?.flatten().map(|e| e.path()).next()).ok_or("receipt")?;
    let given = receipt.strip_prefix(&w.kb)?.display().to_string();
    leave_sub_out(&w)?;
    let verb = GateVerb::Verify {
        receipt: given,
        repo: Some(w.code.clone()),
    };
    let (text, exit) = gate(&w, verb, NOW + 60)?;
    let agree = "[agree] recorded pass exit=0; re-run pass exit=0";
    assert!(exit == 0 && text.contains(agree), "{text}");
    // The person's own tree is as sparse as it was, and so are its settings.
    assert!(!w.code.join("sub/x.txt").exists());
    let on = git(&w.code, &["config", "--get", "core.sparseCheckout"])?;
    assert_eq!(on, "true", "the person's sparse checkout stands");
    Ok(())
}
