//! No path out of `with_worktree` leaves a directory or a registered worktree.
use super::with_worktree;
use crate::error::KbError;
use crate::workspace::{CANCELLED, GitTool, budgets};
use std::path::Path;
use std::process::Command;
use writfold_domain::{GitObjectFormat, GitObjectId};
use writfold_runtime::git::{KbRepository, kb_commit};
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn git(dir: &Path, args: &[&str]) -> std::io::Result<String> {
    let out = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(std::io::Error::other(
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// A repository with one commit, and that commit.
fn repo(dir: &Path) -> std::io::Result<()> {
    git(dir, &["init", "--quiet"])?;
    std::fs::write(dir.join("f"), "x")?;
    git(dir, &["add", "f"])?;
    git(dir, &["commit", "--quiet", "-m", "one"])?;
    Ok(())
}

fn registered(dir: &Path) -> std::io::Result<usize> {
    Ok(git(dir, &["worktree", "list", "--porcelain"])?
        .lines()
        .filter(|l| l.starts_with("worktree "))
        .count())
}

fn is_empty(dir: &Dir) -> std::io::Result<bool> {
    Ok(std::fs::read_dir(dir.path())?.next().is_none())
}

#[test]
fn every_path_out_leaves_no_directory_and_no_registered_worktree() -> TestResult {
    let (kb, base) = (Dir::new("vt-repo")?, Dir::new("vt-base")?);
    repo(kb.path())?;
    let tool = GitTool::locate()?;
    let exe = tool.admit()?;
    let git_dir = kb.path().join(".git");
    let reads = KbRepository {
        git_dir: &git_dir,
        work_tree: None,
        programs: writfold_runtime::git::start::Programs::Off,
    };
    let commit =
        kb_commit(&exe, reads, "HEAD", budgets()?, &CANCELLED)?.ok_or("the commit exists")?;

    // The re-run succeeds: it saw a checked-out tree, which is then gone.
    let seen = with_worktree(base.path(), (&exe, &git_dir), &commit, |tree| {
        Ok(tree.join("f").is_file())
    })?;
    assert!(seen);
    assert!(is_empty(&base)?);
    assert_eq!(registered(kb.path())?, 1);

    // The re-run fails: the error is the caller's and nothing is left.
    let failed = with_worktree::<()>(base.path(), (&exe, &git_dir), &commit, |_| {
        Err(KbError::Refused("rerun failed".into()))
    });
    assert!(matches!(failed, Err(KbError::Refused(_))));
    assert!(is_empty(&base)?);
    assert_eq!(registered(kb.path())?, 1);

    // The re-run unwinds.
    let (b, g, c) = (base.path().to_path_buf(), git_dir.clone(), commit.clone());
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = with_worktree::<()>(&b, (&exe, &g), &c, |_| {
            std::panic::resume_unwind(Box::new("boom"))
        });
    }));
    assert!(caught.is_err());
    assert!(is_empty(&base)?);
    assert_eq!(registered(kb.path())?, 1);

    // The worktree cannot be added (an absent commit).
    let absent = GitObjectId::new(GitObjectFormat::Sha1, "0".repeat(40))?;
    let refused = with_worktree::<()>(base.path(), (&exe, &git_dir), &absent, |_| Ok(()));
    assert!(refused.is_err());
    assert!(is_empty(&base)?);
    assert_eq!(registered(kb.path())?, 1);
    Ok(())
}

#[test]
fn a_damaged_worktree_is_still_cleared_the_directory_and_the_record() -> TestResult {
    let (kb, base) = (Dir::new("vt-repo2")?, Dir::new("vt-base2")?);
    repo(kb.path())?;
    let tool = GitTool::locate()?;
    let exe = tool.admit()?;
    let git_dir = kb.path().join(".git");
    let reads = KbRepository {
        git_dir: &git_dir,
        work_tree: None,
        programs: writfold_runtime::git::start::Programs::Off,
    };
    let commit =
        kb_commit(&exe, reads, "HEAD", budgets()?, &CANCELLED)?.ok_or("the commit exists")?;
    // The re-run deletes the worktree's own `.git` link, so `worktree
    // remove` may no longer recognise the directory; whether Git removes it
    // or refuses, the directory and the record are gone afterwards.
    // A work tree of the person's whose folder is away keeps its entry.
    let theirs = Dir::new("vt-theirs")?;
    let at = theirs.path().join("tree");
    git(
        kb.path(),
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            &at.display().to_string(),
        ],
    )?;
    std::fs::rename(&at, theirs.path().join("away"))?;
    with_worktree(base.path(), (&exe, &git_dir), &commit, |tree| {
        std::fs::remove_file(tree.join(".git"))?;
        Ok(())
    })?;
    assert!(is_empty(&base)?);
    assert_eq!(registered(kb.path())?, 2);
    assert_eq!(
        std::fs::read_dir(git_dir.join("worktrees")).map_or(0, Iterator::count),
        1
    );
    Ok(())
}
