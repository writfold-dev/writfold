//! A link in a gate's scope is taken as Git takes it: by the text it
//! holds, not by what it points to. The subject opens no link, so a link
//! that dangles, loops, or points to a folder, a pipe, a device or a file
//! outside the tree costs nothing and reads nothing.
mod support;

use std::os::unix::fs::symlink;
use std::path::Path;
use std::time::{Duration, Instant};
use support::{NOW, TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn define(dir: &Path, id: &str) -> TestResult {
    let gates = dir.join(".writfold/gates");
    std::fs::create_dir_all(&gates)?;
    let text = format!(
        "schema = \"writfold-gate/1\"\nid = \"{id}\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 60\nscope = [\"**\"]\n"
    );
    std::fs::write(gates.join(format!("{id}.toml")), text)?;
    Ok(())
}

fn gate(w: &World, verb: GateVerb, at: i64) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Gate(verb));
    request.now = Some(at);
    w.run(&request)
}

fn run(w: &World, at: i64) -> TestResult<(String, u8)> {
    gate(
        w,
        GateVerb::Run {
            id: "unit".into(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
            record: None,
            base: None,
        },
        at,
    )
}

/// The state `gate status` gives the gate.
fn state(w: &World) -> TestResult<String> {
    let verb = GateVerb::Status {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    let (text, _) = gate(w, verb, NOW + 3600)?;
    let prefix = "gate unit [";
    let line = text
        .lines()
        .find(|l| l.starts_with(prefix))
        .ok_or(format!("no row for the gate:\n{text}"))?;
    Ok(line[prefix.len()..]
        .split(']')
        .next()
        .unwrap_or_default()
        .to_owned())
}

fn commit_all(dir: &Path, message: &str) -> TestResult {
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", message])?;
    Ok(())
}

/// A world with the gate, and two files of the same bytes in the code.
fn linked() -> TestResult<World> {
    let w = world(&[])?;
    define(&w.kb, "unit")?;
    std::fs::write(w.code.join("a.txt"), "the same bytes\n")?;
    std::fs::write(w.code.join("b.txt"), "the same bytes\n")?;
    commit_all(&w.code, "two files")?;
    Ok(w)
}

/// Run the gate and see it satisfied.
fn satisfied(w: &World, at: i64) -> TestResult {
    let (text, exit) = run(w, at)?;
    if exit != 0 || state(w)? != "satisfied" {
        return Err(format!("the gate did not pass: exit {exit}\n{text}").into());
    }
    Ok(())
}

#[test]
fn committing_a_link_a_receipt_was_taken_on_leaves_it_satisfied() -> TestResult {
    let w = linked()?;
    symlink("a.txt", w.code.join("l"))?;
    satisfied(&w, NOW)?;
    commit_all(&w.code, "the link")?;
    assert_eq!(state(&w)?, "satisfied", "the same link, committed");
    Ok(())
}

#[test]
fn a_link_turned_to_another_file_of_the_same_bytes_is_a_change() -> TestResult {
    let w = linked()?;
    symlink("a.txt", w.code.join("l"))?;
    satisfied(&w, NOW)?;
    std::fs::remove_file(w.code.join("l"))?;
    symlink("b.txt", w.code.join("l"))?;
    assert_eq!(state(&w)?, "stale", "a commit would differ");
    Ok(())
}

#[test]
fn a_link_replaced_by_a_copy_of_its_file_is_a_change() -> TestResult {
    let w = linked()?;
    symlink("a.txt", w.code.join("l"))?;
    satisfied(&w, NOW)?;
    std::fs::remove_file(w.code.join("l"))?;
    std::fs::copy(w.code.join("a.txt"), w.code.join("l"))?;
    assert_eq!(state(&w)?, "stale", "a commit would differ");
    Ok(())
}

#[test]
fn a_link_and_a_file_that_holds_the_links_text_are_not_the_same() -> TestResult {
    let w = linked()?;
    symlink("a.txt", w.code.join("l"))?;
    commit_all(&w.code, "the link")?;
    satisfied(&w, NOW)?;
    // The same blob in Git, under another mode: another tree.
    std::fs::remove_file(w.code.join("l"))?;
    std::fs::write(w.code.join("l"), "a.txt")?;
    assert_eq!(state(&w)?, "stale", "a file in the link's place");
    commit_all(&w.code, "a file in its place")?;
    assert_eq!(state(&w)?, "stale", "committed");
    Ok(())
}

#[test]
fn a_link_out_of_the_tree_reads_nothing_out_there() -> TestResult {
    let w = linked()?;
    let outside = w.base.join("outside.txt");
    std::fs::write(&outside, "a secret\n")?;
    symlink(&outside, w.code.join("l"))?;
    satisfied(&w, NOW)?;
    // What lies out there is no part of the tree: a change of it is none.
    std::fs::write(&outside, "another secret\n")?;
    assert_eq!(state(&w)?, "satisfied", "the tree is as it was");
    commit_all(&w.code, "the link")?;
    assert_eq!(state(&w)?, "satisfied", "committed");
    Ok(())
}

/// A gate runs and stays satisfied over a link Git can store and nothing
/// can read, in the time a link takes.
fn costs_nothing(name: &str, target: &Path) -> TestResult {
    let w = linked()?;
    symlink(target, w.code.join("l"))?;
    let began = Instant::now();
    satisfied(&w, NOW)?;
    commit_all(&w.code, name)?;
    assert_eq!(state(&w)?, "satisfied", "{name}, committed");
    let took = began.elapsed();
    assert!(took < Duration::from_secs(20), "{name}: {took:?}");
    Ok(())
}

#[test]
fn a_link_that_dangles_is_its_text() -> TestResult {
    costs_nothing("dangling", Path::new("nowhere"))
}

#[test]
fn a_link_to_a_folder_is_its_text() -> TestResult {
    costs_nothing("folder", Path::new("src"))
}

#[test]
fn a_link_to_itself_is_its_text() -> TestResult {
    costs_nothing("itself", Path::new("l"))
}

#[test]
fn a_link_to_a_pipe_is_not_opened() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("kb-pipe")?;
    let pipe = dir.path().join("pipe");
    let made = writfold_runtime::testdir::command("mkfifo")
        .arg(&pipe)
        .status()?;
    assert!(made.success(), "mkfifo");
    costs_nothing("pipe", &pipe)
}

#[test]
fn a_link_to_a_device_is_not_read() -> TestResult {
    costs_nothing("device", Path::new("/dev/zero"))
}

#[test]
fn a_link_to_a_file_of_many_gigabytes_is_not_read() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("kb-big")?;
    let big = dir.path().join("big");
    // Sparse: it takes no room, and reading it would take long.
    std::fs::File::create(&big)?.set_len(64 << 30)?;
    costs_nothing("big", &big)
}

/// The digest of the dirty paths that the newest receipt holds.
fn dirty_digest(w: &World) -> TestResult<String> {
    let dir = w.kb.join(format!("runs/{RUN}/gates"));
    let mut receipts: Vec<_> = (std::fs::read_dir(dir)?.flatten())
        .map(|entry| entry.path())
        .collect();
    receipts.sort();
    let newest = receipts.last().ok_or("no receipt")?;
    let receipt: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(newest)?)?;
    let found = receipt.pointer("/subject/dirty_digest");
    Ok(found
        .and_then(|digest| digest.as_str())
        .ok_or_else(|| format!("no digest of the dirty paths in {receipt}"))?
        .to_owned())
}

#[test]
fn a_receipt_on_a_dirty_link_says_another_thing_than_one_on_a_file_of_its_text() -> TestResult {
    let w = linked()?;
    symlink("a.txt", w.code.join("l"))?;
    satisfied(&w, NOW)?;
    let on_the_link = dirty_digest(&w)?;
    std::fs::remove_file(w.code.join("l"))?;
    std::fs::write(w.code.join("l"), "a.txt")?;
    satisfied(&w, NOW + 60)?;
    assert_ne!(dirty_digest(&w)?, on_the_link);
    Ok(())
}
