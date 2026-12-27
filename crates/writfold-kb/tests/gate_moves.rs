//! A move Git knows of (`git mv`, or a moved file marked to be added) is
//! one entry of `git status` that names two paths: where the file is now,
//! and where it was. The file is gone from where it was, and the subject
//! says so, as it does for the same work tree when Git was told nothing.
//! The status is asked with `--no-renames` for that: each of the two paths
//! is an entry of its own, and each is looked at.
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

/// The same work tree whatever Git was told of the move: the receipt of a
/// plain `mv` stays good after each way of telling it.
#[test]
fn a_move_git_was_told_of_is_the_move_it_was_not_told_of() -> TestResult {
    let w = files("**")?;
    std::fs::rename(w.code.join("a.txt"), w.code.join("z.txt"))?;
    satisfied(&w, NOW)?;
    // Staged whole: one entry, `R.`, `z.txt` from `a.txt`.
    git(&w.code, &["add", "-A"])?;
    let told = git(&w.code, &["status", "--porcelain"])?;
    assert_eq!(told, "R  a.txt -> z.txt", "Git lists one move");
    assert_eq!(state(&w)?, "satisfied", "staged: {told}");
    // Only marked to be added: `.R`, a move in the work tree.
    git(&w.code, &["reset", "-q"])?;
    git(&w.code, &["add", "-N", "z.txt"])?;
    let told = git(&w.code, &["status", "--porcelain"])?;
    assert_eq!(told, " R a.txt -> z.txt", "Git lists one move");
    assert_eq!(state(&w)?, "satisfied", "marked to be added: {told}");
    Ok(())
}

/// A file moved out of the gate's scope is gone from it.
#[test]
fn a_file_moved_out_of_the_scope_turns_a_receipt_stale() -> TestResult {
    for told in ["mv", "add -N", "nothing"] {
        let w = files("a.txt")?;
        satisfied(&w, NOW)?;
        match told {
            "mv" => {
                git(&w.code, &["mv", "a.txt", "z.txt"])?;
            }
            _ => std::fs::rename(w.code.join("a.txt"), w.code.join("z.txt"))?,
        }
        if told == "add -N" {
            git(&w.code, &["add", "-N", "z.txt"])?;
        }
        assert_eq!(state(&w)?, "stale", "{told}: a.txt is not there");
        // Put back, it is as committed again.
        std::fs::rename(w.code.join("z.txt"), w.code.join("a.txt"))?;
        git(&w.code, &["add", "-A"])?;
        assert_eq!(state(&w)?, "satisfied", "{told}: put back");
    }
    Ok(())
}
