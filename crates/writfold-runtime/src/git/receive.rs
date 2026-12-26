//! Local pre-receive reads and writes to a disposable repository only.
use super::kb::{KbRepository, object_id, read, write};
use super::start::Programs;
use super::{GitBudgets, GitError, GitExecutable, pinned_blobs};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use writfold_domain::{GitObjectFormat, GitObjectId};

/// Only an exact, direct, full ref to a commit. No revision parsing, tag
/// peeling, symbolic aliases, suffix matches or fallback to HEAD.
pub fn receive_tip(
    git: &GitExecutable<'_>,
    git_dir: &Path,
    name: &str,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Option<GitObjectId>, GitError> {
    if !name.starts_with("refs/") {
        return Ok(None);
    }
    let repo = KbRepository {
        git_dir,
        work_tree: None,
        programs: Programs::Checked,
    };
    let args = [
        "for-each-ref",
        "--format=%(refname)%00%(objectname)%00%(objecttype)%00%(symref)",
        "--",
        name,
    ];
    let out = read(git, repo, &args, &[], budgets, cancelled)?;
    for line in out.split(|b| *b == b'\n') {
        let mut fields = line.split(|b| *b == 0);
        if fields.next() != Some(name.as_bytes()) {
            continue;
        }
        let oid = fields
            .next()
            .and_then(|b| std::str::from_utf8(b).ok())
            .and_then(object_id);
        if fields.next() == Some(b"commit") && fields.next() == Some(b"") {
            return Ok(oid);
        }
    }
    Ok(None)
}

/// Initialise a new private work tree, borrowing only the local object
/// directories supplied by the receiver (including Git's quarantine).
pub fn receive_init(
    git: &GitExecutable<'_>,
    top: &Path,
    format: GitObjectFormat,
    objects: &[PathBuf],
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<(), GitError> {
    let git_dir = top.join(".git");
    std::fs::create_dir(top)?;
    std::fs::create_dir(&git_dir)?;
    let repo = KbRepository {
        git_dir: &git_dir,
        work_tree: Some(top),
        programs: Programs::Checked,
    };
    let hash = match format {
        GitObjectFormat::Sha1 => "--object-format=sha1",
        GitObjectFormat::Sha256 => "--object-format=sha256",
    };
    write(
        git,
        repo,
        &["init", "--quiet", "--template=", hash],
        &[],
        budgets,
        cancelled,
    )?;
    let mut list = String::new();
    for dir in objects {
        let path = dir
            .to_str()
            .filter(|s| dir.is_absolute() && !s.contains(['\r', '\n']))
            .ok_or(GitError::UnsupportedProfile("invalid object directory"))?;
        list.push_str(path);
        list.push('\n');
    }
    std::fs::write(git_dir.join("objects/info/alternates"), list)?;
    Ok(())
}

/// One regular file, with the approved bytes *before* any checkout
/// conversions (in particular, not subject to candidate attributes).
pub struct PolicyFile {
    pub path: String,
    pub executable: bool,
    pub bytes: Vec<u8>,
}

/// Read the complete policy subtree. Reject links, gitlinks and paths
/// that cannot be reproduced literally under a private directory.
pub fn receive_files(
    git: &GitExecutable<'_>,
    git_dir: &Path,
    policy: &GitObjectId,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<PolicyFile>, GitError> {
    let repo = KbRepository {
        git_dir,
        work_tree: None,
        programs: Programs::Checked,
    };
    let args = [
        "ls-tree",
        "-rz",
        "--full-tree",
        policy.as_str(),
        "--",
        ".writfold",
    ];
    let out = read(git, repo, &args, &[], budgets, cancelled)?;
    let mut paths = Vec::new();
    let mut ids = Vec::new();
    let invalid = || {
        GitError::UnsupportedProfile(
            ".writfold must be a tree of regular files without symlinks or gitlinks",
        )
    };
    for entry in out.split(|b| *b == 0).filter(|e| !e.is_empty()) {
        let (meta, path) = std::str::from_utf8(entry)
            .ok()
            .and_then(|s| s.split_once('\t'))
            .ok_or_else(invalid)?;
        let (mode, id) = meta.split_once(" blob ").ok_or_else(invalid)?;
        if !path.starts_with(".writfold/")
            || path
                .split('/')
                .any(|c| matches!(c, "" | "." | ".." | ".git"))
            || !matches!(mode, "100644" | "100755")
        {
            return Err(invalid());
        }
        paths.push((path.to_owned(), mode == "100755"));
        ids.push(object_id(id).ok_or_else(invalid)?);
    }
    let blobs = pinned_blobs(git, git_dir, &ids, budgets, cancelled)?;
    Ok(paths
        .into_iter()
        .zip(blobs)
        .map(|((path, executable), bytes)| PolicyFile {
            path,
            executable,
            bytes,
        })
        .collect())
}

/// Detached checkout. Put policy entries in the *index* as well so even
/// additions ignored by the candidate are visible to gate scope reads.
/// The caller replaces the on-disk subtree from the literal blob bytes.
pub fn receive_checkout(
    git: &GitExecutable<'_>,
    repo: KbRepository<'_>,
    candidate: &GitObjectId,
    policy: &GitObjectId,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<(), GitError> {
    let detach = ["checkout", "--quiet", "--detach", candidate.as_str()];
    write(git, repo, &detach, &[], budgets, cancelled)?;
    let reset = ["reset", "--quiet", policy.as_str(), "--", ".writfold"];
    write(git, repo, &reset, &[], budgets, cancelled)?;
    Ok(())
}
