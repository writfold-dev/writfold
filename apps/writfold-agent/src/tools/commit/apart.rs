//! A commit on a branch from a child's own tree (#1440). That tree stands on
//! a snapshot of the operator's uncommitted files, so the commit is made on
//! the commit of theirs below it, with what the child changed and nothing
//! else, and no branch is made that reaches a snapshot.
use super::git::{Git, Said};
use crate::trees::{EARLIER, SUBJECT, Snapshot};
use writfold_harness::claim::Claimed;
use writfold_harness::event::PlannedCommit;

/// Whether `ancestor` is `of` or below it.
fn below(git: &Git, ancestor: &str, of: &str) -> Result<bool, String> {
    let said = git.run(&["merge-base", "--is-ancestor", ancestor, of])?;
    yes_or_no(&said, "merge-base")
}

/// The answer of a command that says no with exit 1; anything else it ends
/// with is no answer.
fn yes_or_no(said: &Said, step: &str) -> Result<bool, String> {
    match said.code {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(format!("git {step} failed: {}", said.err)),
    }
}

/// Refuse a branch at `tip` where a snapshot lies below it that no branch,
/// tag or remote holds yet. It is known by its message, so one of an earlier
/// session or process is known too.
pub(super) fn unmarked(git: &Git, tip: &str) -> Result<(), String> {
    let (new, earlier) = (format!("--grep={SUBJECT}"), format!("--grep={EARLIER}"));
    let log = [
        "log",
        "--format=%H%x09%P%x09%s",
        "--fixed-strings",
        &new,
        &earlier,
        tip,
        "--not",
        "--branches",
        "--tags",
        "--remotes",
    ];
    let listed = git.run(&log)?;
    if !listed.ok {
        return Err(format!("git log failed: {}", listed.err));
    }
    let found = listed.line().lines().find_map(|line| {
        let mut parts = line.splitn(3, '\t');
        let (_, parents, subject) = (parts.next()?, parts.next()?, parts.next()?);
        [SUBJECT, EARLIER]
            .contains(&subject)
            .then(|| parents.chars().take(12).collect::<String>())
    });
    match found {
        None => Ok(()),
        Some(under) => Err(format!(
            "this would start a branch on a snapshot of uncommitted files that a child's tree was made from: no branch is made there; next: name {under}, the commit the snapshot stands on, or another commit of yours"
        )),
    }
}

/// The commit a new branch starts at when `base` is asked: the operator's
/// own where it is a snapshot, and none that is built on one.
pub(super) fn base(git: &Git, base: String, snapshots: &[Snapshot]) -> Result<String, String> {
    if let Some(snapshot) = snapshots.iter().find(|snapshot| snapshot.base == base) {
        return Ok(snapshot.head.clone());
    }
    for snapshot in snapshots {
        // A work folder's repository does not have it, nor does one that
        // has pruned it: nothing there stands on it.
        let held = git.run(&["cat-file", "-e", &snapshot.base])?.ok;
        if held && below(git, &snapshot.base, &base)? {
            return Err("the base holds a snapshot of the operator's uncommitted files: no branch is started there; next: name a commit of the repository's own".to_owned());
        }
    }
    unmarked(git, &base)?;
    Ok(base)
}

/// Make `plan` say what a commit in a tree on `snapshot` would be: its parent
/// is the operator's commit, and a file that both they and the child changed
/// cannot be in it. With no `branch` asked, the commit stays on the tree's own
/// detached HEAD, which nothing pushes.
pub(super) fn planned(git: &Git, plan: &mut PlannedCommit, snapshot: &Snapshot, branch: bool) {
    if plan.barred.is_some() {
        return;
    }
    if let Err(why) = judged(git, plan, snapshot, branch) {
        plan.barred = Some(why);
    }
}

fn judged(
    git: &Git,
    plan: &mut PlannedCommit,
    snapshot: &Snapshot,
    branch: bool,
) -> Result<(), String> {
    if !branch {
        let on = git.run(&["symbolic-ref", "-q", "--short", "HEAD"])?.ok;
        let stands_apart = snapshot.base != snapshot.head;
        return match on && stands_apart && below(git, &snapshot.base, "HEAD")? {
            true => Err("this tree is on a branch that holds a snapshot of the operator's uncommitted files: nothing is committed to it; next: name a new branch".to_owned()),
            false => Ok(()),
        };
    }
    plan.parent = Some(snapshot.head.clone());
    let mut both = Vec::new();
    for (path, _) in &plan.files {
        let differs = [
            "diff",
            "--quiet",
            &snapshot.head,
            &snapshot.base,
            "--",
            path,
        ];
        // `diff --quiet` ends with 0 where nothing differs.
        if !yes_or_no(&git.run(&differs)?, "diff")? {
            both.push(format!("{path:?}"));
        }
    }
    match both.is_empty() {
        true => Ok(()),
        false => Err(format!(
            "the operator had uncommitted changes in {} when this tree was made, and what you changed there cannot be told from theirs: no commit on a branch holds it; next: finish, so that your parent adopts your work and the operator commits it, or name other files",
            both.join(", ")
        )),
    }
}

/// Commit `files` on `parent` in an index of its own and make `branch` at
/// that commit. The tree's HEAD and index stay, so the child's work is still
/// there to be sealed and adopted.
pub(super) fn commit(
    git: &mut Git,
    claimed: &Claimed,
    (parent, branch, message): (&str, &str, &str),
    files: &[&str],
    snapshots: &[Snapshot],
) -> Result<String, String> {
    static MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nth = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // A name nothing else can have put there first.
    let salt = std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), nth);
    let index = std::env::temp_dir().join(format!(
        "writfold-apart-{}-{salt:016x}.index",
        std::process::id()
    ));
    git.use_index(Some(index.clone()));
    let made = written(git, claimed, (parent, message), files);
    git.use_index(None);
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a leftover temporary file does not change what is reported"
    )]
    let _ = std::fs::remove_file(&index);
    let made = made?;
    for snapshot in snapshots {
        if below(git, &snapshot.base, &made)? {
            return Err("the commit would hold a snapshot of the operator's uncommitted files: no branch was made".to_owned());
        }
    }
    unmarked(git, &made)?;
    let held = format!("refs/heads/{branch}");
    // An empty old value: the ref must not be there.
    said(
        git.change(claimed, &["update-ref", &held, &made, ""])?,
        "update-ref",
    )?;
    Ok(made)
}

fn said(said: Said, step: &str) -> Result<String, String> {
    match said.ok {
        true => Ok(said.line()),
        false => Err(format!("git {step} failed: {}", said.err)),
    }
}

/// The commit of `files` on `parent`, in the index `git` now uses.
fn written(
    git: &mut Git,
    claimed: &Claimed,
    (parent, message): (&str, &str),
    files: &[&str],
) -> Result<String, String> {
    said(git.change(claimed, &["read-tree", parent])?, "read-tree")?;
    for path in files {
        let there = std::fs::symlink_metadata(git.at.join(path)).is_ok()
            || git.run(&["ls-files", "--error-unmatch", "--", path])?.ok;
        if there {
            said(git.change(claimed, &["add", "-A", "--", path])?, "add")?;
        }
    }
    let tree = said(git.change(claimed, &["write-tree"])?, "write-tree")?;
    let signs = git
        .silence()?
        .iter()
        .skip(1)
        .step_by(2)
        .rev()
        .find_map(|entry| {
            let (key, value) = entry.split_once('\n').unwrap_or((entry, "true"));
            (key == "commit.gpgsign").then(|| {
                let word = ["true", "yes", "on"];
                word.iter().any(|one| value.eq_ignore_ascii_case(one))
                    || value.parse::<i64>().is_ok_and(|number| number != 0)
            })
        });
    let mut commit = vec!["commit-tree", &tree, "-p", parent, "-F", "-"];
    if signs == Some(true) {
        commit.push("-S");
    }
    said(git.fed(claimed, &commit, message)?, "commit-tree")
}
