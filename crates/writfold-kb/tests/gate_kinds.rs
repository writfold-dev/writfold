//! A gate's subject holds each path as Git would commit it: its kind
//! (regular, executable, link, submodule) beside its content. So a change
//! of the executable bit or of a submodule's commit is a change, and
//! committing the tree a receipt was taken on changes nothing, also where
//! Git does not trust the file system's modes or links
//! (`core.fileMode=false`, `core.symlinks=false`). A receipt of the form
//! before this is said to be of an older form.
mod support;

use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::Path;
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

fn mode(file: &Path, mode: u32) -> TestResult {
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(mode))?;
    Ok(())
}

#[test]
fn the_executable_bit_is_part_of_the_subject() -> TestResult {
    let w = linked()?;
    satisfied(&w, NOW)?;
    mode(&w.code.join("a.txt"), 0o755)?;
    assert_eq!(state(&w)?, "stale", "made executable");
    commit_all(&w.code, "executable")?;
    assert_eq!(state(&w)?, "stale", "committed");
    // Taking the bit away again gives the tree the receipt was taken on.
    mode(&w.code.join("a.txt"), 0o644)?;
    assert_eq!(state(&w)?, "satisfied", "as the receipt saw it");
    Ok(())
}

#[test]
fn committing_an_executable_file_a_receipt_was_taken_on_leaves_it_satisfied() -> TestResult {
    let w = linked()?;
    std::fs::write(w.code.join("run.sh"), "#!/bin/sh\n")?;
    mode(&w.code.join("run.sh"), 0o755)?;
    mode(&w.code.join("b.txt"), 0o755)?;
    satisfied(&w, NOW)?;
    commit_all(&w.code, "a new script and a changed bit")?;
    assert_eq!(state(&w)?, "satisfied");
    Ok(())
}

#[test]
fn where_git_does_not_trust_the_bit_the_index_counts_and_not_the_file() -> TestResult {
    let w = linked()?;
    git(&w.code, &["config", "core.fileMode", "false"])?;
    satisfied(&w, NOW)?;
    // A drive with no executable bit shows every file as executable.
    for file in ["a.txt", "b.txt", "src/ledger.rs"] {
        mode(&w.code.join(file), 0o777)?;
    }
    assert_eq!(state(&w)?, "satisfied", "Git would commit nothing");
    // A new file there is committed as a regular one, whatever it shows.
    std::fs::write(w.code.join("new.txt"), "new\n")?;
    mode(&w.code.join("new.txt"), 0o777)?;
    satisfied(&w, NOW + 60)?;
    commit_all(&w.code, "a new file")?;
    assert_eq!(state(&w)?, "satisfied", "committed as Git sees it");
    let listed = git(&w.code, &["ls-tree", "HEAD", "new.txt"])?;
    assert!(listed.starts_with("100644 "), "{listed}");
    // A changed file there keeps the mode the index holds.
    std::fs::write(w.code.join("a.txt"), "other bytes\n")?;
    satisfied(&w, NOW + 120)?;
    commit_all(&w.code, "changed")?;
    assert_eq!(state(&w)?, "satisfied", "a changed file, committed");
    Ok(())
}

#[test]
fn where_git_keeps_links_as_files_the_index_counts_and_not_the_file() -> TestResult {
    let w = linked()?;
    symlink("a.txt", w.code.join("l"))?;
    commit_all(&w.code, "the link")?;
    satisfied(&w, NOW)?;
    // As Git checks a link out where links cannot be made: a file that
    // holds the link's text.
    git(&w.code, &["config", "core.symlinks", "false"])?;
    std::fs::remove_file(w.code.join("l"))?;
    std::fs::write(w.code.join("l"), "a.txt")?;
    assert_eq!(state(&w)?, "satisfied", "the same link to Git");
    // Its text changed: a link still, and the same after the commit.
    std::fs::write(w.code.join("l"), "b.txt")?;
    assert_eq!(state(&w)?, "stale", "the link points elsewhere");
    satisfied(&w, NOW + 60)?;
    commit_all(&w.code, "the link points elsewhere")?;
    assert_eq!(state(&w)?, "satisfied", "committed");
    let listed = git(&w.code, &["ls-tree", "HEAD", "l"])?;
    assert!(listed.starts_with("120000 "), "{listed}");
    Ok(())
}

/// A repository of one commit at `at`, and that commit.
fn library(at: &Path) -> TestResult<String> {
    std::fs::create_dir_all(at)?;
    git(at, &["init", "-q"])?;
    std::fs::write(at.join("x"), "1\n")?;
    commit_all(at, "one")?;
    git(at, &["rev-parse", "HEAD"])
}

/// One more commit in the repository at `at`.
fn moved(at: &Path, text: &str) -> TestResult {
    std::fs::write(at.join("x"), text)?;
    commit_all(at, text.trim())
}

#[test]
fn a_submodule_is_the_commit_checked_out_there() -> TestResult {
    let w = linked()?;
    let origin = w.base.join("lib");
    library(&origin)?;
    let url = origin.display().to_string();
    let allow = ["-c", "protocol.file.allow=always"];
    git(
        &w.code,
        &[&allow[..], &["submodule", "add", "-q", &url, "lib"]].concat(),
    )?;
    commit_all(&w.code, "a submodule")?;
    satisfied(&w, NOW)?;
    let inner = w.code.join("lib");
    moved(&inner, "2\n")?;
    assert_eq!(state(&w)?, "stale", "moved to another commit");
    // A receipt on the moved submodule: moving it again is a change, and
    // committing where it stands is none.
    satisfied(&w, NOW + 60)?;
    moved(&inner, "3\n")?;
    assert_eq!(state(&w)?, "stale", "moved again");
    satisfied(&w, NOW + 120)?;
    commit_all(&w.code, "the submodule moved")?;
    assert_eq!(state(&w)?, "satisfied", "committed");
    Ok(())
}

#[test]
fn a_repository_in_the_tree_that_git_would_add_as_a_submodule_is_its_commit() -> TestResult {
    let w = linked()?;
    let inner = w.code.join("lib");
    library(&inner)?;
    satisfied(&w, NOW)?;
    moved(&inner, "2\n")?;
    assert_eq!(state(&w)?, "stale", "moved to another commit");
    satisfied(&w, NOW + 60)?;
    commit_all(&w.code, "added as Git adds it")?;
    assert_eq!(state(&w)?, "satisfied", "committed");
    let listed = git(&w.code, &["ls-tree", "HEAD", "lib"])?;
    assert!(listed.starts_with("160000 "), "{listed}");
    Ok(())
}

#[test]
fn a_receipt_of_the_form_before_is_said_to_be_of_an_older_form() -> TestResult {
    let w = linked()?;
    satisfied(&w, NOW)?;
    // As a receipt was written before: no form, and a digest of that
    // time, which no digest of this form equals.
    let file = support::form::only(&w.kb.join(format!("runs/{RUN}/gates")))?;
    support::form::reform(&file, "scope", None)?;
    let verb = GateVerb::Status {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    let (said, _) = gate(&w, verb, NOW + 3600)?;
    assert!(said.contains("gate unit [stale]"), "{said}");
    assert!(
        said.contains("older form") && said.contains("run the gate again"),
        "{said}"
    );
    assert!(!said.contains("changed in scope"), "{said}");
    // Run again at its commit it is not said to disagree: the two digests
    // cannot be compared.
    let verb = GateVerb::Verify {
        receipt: file.strip_prefix(&w.kb)?.display().to_string(),
        repo: None,
    };
    let (said, _) = gate(&w, verb, NOW + 7200)?;
    assert!(
        said.contains("[inconclusive]") && said.contains("older form"),
        "{said}"
    );
    assert!(!said.contains("differs from the receipt"), "{said}");
    Ok(())
}

#[test]
fn a_pipe_where_a_file_was_is_not_opened_and_a_folder_there_is_no_path() -> TestResult {
    let w = linked()?;
    satisfied(&w, NOW)?;
    std::fs::remove_file(w.code.join("a.txt"))?;
    let made = writfold_runtime::testdir::command("mkfifo")
        .arg(w.code.join("a.txt"))
        .status()?;
    assert!(made.success(), "mkfifo");
    assert_eq!(state(&w)?, "stale", "a pipe in the file's place");
    satisfied(&w, NOW + 60)?;
    // A folder there: the file is gone and the files under it are new,
    // which is what a commit records.
    std::fs::remove_file(w.code.join("a.txt"))?;
    std::fs::create_dir(w.code.join("a.txt"))?;
    std::fs::write(w.code.join("a.txt/inner"), "inner\n")?;
    assert_eq!(state(&w)?, "stale", "a folder in the file's place");
    satisfied(&w, NOW + 120)?;
    commit_all(&w.code, "a folder in its place")?;
    assert_eq!(state(&w)?, "satisfied", "committed");
    Ok(())
}

#[test]
fn files_changed_inside_a_submodule_are_not_part_of_the_subject() -> TestResult {
    let w = linked()?;
    let origin = w.base.join("lib");
    library(&origin)?;
    let url = origin.display().to_string();
    let allow = ["-c", "protocol.file.allow=always"];
    // Without a submodule in scope a run says nothing of one.
    let (said, _) = run(&w, NOW - 60)?;
    assert!(!said.contains("submodule"), "{said}");
    git(
        &w.code,
        &[&allow[..], &["submodule", "add", "-q", &url, "lib"]].concat(),
    )?;
    commit_all(&w.code, "a submodule")?;
    // A commit of the outer repository records the submodule's commit and
    // nothing of the files in it, and so does the digest. The run that
    // makes the receipt says so, once, and names the submodule.
    let (said, _) = run(&w, NOW)?;
    let note = "1 submodule in scope (lib): what is changed inside a submodule and not committed there is not covered";
    assert_eq!(said.matches(note).count(), 1, "{said}");
    std::fs::write(w.code.join("lib/x"), "changed and not committed\n")?;
    assert_eq!(state(&w)?, "satisfied");
    // One that is not checked out has nothing inside to change.
    git(&w.code, &["submodule", "deinit", "-q", "-f", "lib"])?;
    let (said, _) = run(&w, NOW + 60)?;
    assert!(!said.contains("submodule"), "{said}");
    Ok(())
}

#[test]
fn a_tracked_submodule_whose_commit_cannot_be_read_is_not_a_deleted_one() -> TestResult {
    let w = linked()?;
    let origin = w.base.join("lib");
    library(&origin)?;
    let url = origin.display().to_string();
    let allow = ["-c", "protocol.file.allow=always"];
    git(
        &w.code,
        &[&allow[..], &["submodule", "add", "-q", &url, "lib"]].concat(),
    )?;
    commit_all(&w.code, "a submodule")?;
    // The submodule moves and the move is staged; a receipt on that tree
    // with the submodule's folder gone.
    let inner = w.code.join("lib");
    moved(&inner, "2\n")?;
    git(&w.code, &["add", "lib"])?;
    let aside = w.base.join("lib-aside");
    std::fs::rename(&inner, &aside)?;
    satisfied(&w, NOW)?;
    // It is back, on a branch with no commit: Git lists it as changed and
    // there is no commit to name.
    std::fs::rename(&aside, &inner)?;
    git(&inner, &["checkout", "-q", "--orphan", "nothing"])?;
    let status = git(&w.code, &["status", "--porcelain=v2"])?;
    assert!(status.contains(" 160000 160000 160000 "), "{status}");
    assert_eq!(state(&w)?, "stale", "there, and not the deleted one");
    Ok(())
}

#[test]
fn twenty_thousand_dirty_links_start_no_git_each() -> TestResult {
    let w = linked()?;
    std::fs::create_dir(w.code.join("links"))?;
    for n in 0..20_000 {
        symlink(format!("../a.txt#{n}"), w.code.join(format!("links/l{n}")))?;
    }
    let before = std::time::Instant::now();
    satisfied(&w, NOW)?;
    let took = before.elapsed();
    // A Git for each link is some milliseconds each: a minute and more
    // for a run and the look after it.
    assert!(took.as_secs() < 20, "{took:?}");
    // And the ids are Git's: committing them changes nothing.
    commit_all(&w.code, "many links")?;
    assert_eq!(state(&w)?, "satisfied", "committed");
    Ok(())
}

#[test]
fn in_a_repository_of_sha256_ids_a_links_id_is_gits_too() -> TestResult {
    let w = linked()?;
    // The same files in a repository whose objects are named by SHA-256.
    std::fs::remove_dir_all(w.code.join(".git"))?;
    git(&w.code, &["init", "-q", "--object-format=sha256"])?;
    commit_all(&w.code, "as sha256")?;
    assert_eq!(git(&w.code, &["rev-parse", "HEAD"])?.trim().len(), 64);
    symlink("a.txt", w.code.join("l"))?;
    satisfied(&w, NOW)?;
    commit_all(&w.code, "a link")?;
    assert_eq!(state(&w)?, "satisfied", "committed");
    Ok(())
}
