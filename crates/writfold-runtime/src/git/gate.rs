//! Supervised Git commands for `writfold kb gate`: the blobs of a commit's
//! tree, the blob IDs of work-tree files, and a detached worktree at a
//! recorded commit for `gate verify`. Like the KB reads, these run against
//! the user's own repository in the closed environment; adding and removing
//! the verification worktree writes worktree metadata into it and nothing
//! else.
use super::kb::{object_id, read, write, write_set};
use super::start::Programs;
use super::{GitBudgets, GitError, GitExecutable, KbRepository};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use writfold_domain::GitObjectId;

/// One blob (or other tree entry) of a commit: its path and object ID.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GateEntry {
    pub path: String,
    pub id: String,
    /// The entry's mode, as the tree holds it: `0o100644` a regular file,
    /// `0o100755` an executable one, `0o120000` a link (its blob is the
    /// text it holds), `0o160000` a submodule (its ID is a commit).
    pub mode: u32,
}

/// Every entry of `commit`'s tree, recursively, as top-relative paths.
/// Runs in-process via `gix-odb` (#1894); non-UTF-8 paths are refused.
pub fn gate_ls_tree(
    _executable: &GitExecutable<'_>,
    git_dir: &Path,
    commit: &GitObjectId,
    _budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<GateEntry>, GitError> {
    super::gix_read::ls_tree(git_dir, commit, cancelled)
}

/// Native `git ls-tree -r -z` reference implementation, kept for differential
/// parity testing against [`gate_ls_tree`] (#1894).
#[expect(
    clippy::map_err_ignore,
    reason = "Utf8Error only carries a byte offset; the refusal names the field that was not UTF-8"
)]
pub fn gate_ls_tree_native(
    executable: &GitExecutable<'_>,
    git_dir: &Path,
    commit: &GitObjectId,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<GateEntry>, GitError> {
    let repository = KbRepository {
        git_dir,
        work_tree: None,
        programs: Programs::Checked,
    };
    let args = ["ls-tree", "-r", "-z", "--full-tree", commit.as_str()];
    let output = read(executable, repository, &args, &[], budgets, cancelled)?;
    let mut entries = Vec::new();
    for record in output.split(|&b| b == 0).filter(|r| !r.is_empty()) {
        let line = std::str::from_utf8(record).map_err(|_| GitError::Malformed("tree path"))?;
        let (meta, path) = line
            .split_once('\t')
            .ok_or(GitError::Malformed("ls-tree entry"))?;
        let id = meta
            .rsplit(' ')
            .next()
            .ok_or(GitError::Malformed("ls-tree entry"))?;
        let mode = meta.split(' ').next().unwrap_or_default();
        entries.push(GateEntry {
            path: path.to_owned(),
            id: id.to_owned(),
            mode: u32::from_str_radix(mode, 8).map_err(|_| GitError::Malformed("ls-tree mode"))?,
        });
    }
    Ok(entries)
}

/// One blob of a tree with its size in bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SizedEntry {
    pub path: String,
    pub id: String,
    pub size: u64,
}

/// Every blob of `commit`'s tree, recursively, with its size. Submodules and
/// other non-blob entries are left out; non-UTF-8 paths are refused. Runs
/// in-process via `gix-odb` (#1894).
pub fn store_ls_tree(
    _executable: &GitExecutable<'_>,
    git_dir: &Path,
    commit: &GitObjectId,
    _budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<SizedEntry>, GitError> {
    super::gix_read::sized_ls_tree(git_dir, commit, cancelled)
}

/// Native `git ls-tree -r -l -z` reference implementation for differential
/// parity testing against [`store_ls_tree`] (#1894).
#[expect(
    clippy::map_err_ignore,
    reason = "Utf8Error only carries a byte offset; the refusal names the field that was not UTF-8"
)]
pub fn store_ls_tree_native(
    executable: &GitExecutable<'_>,
    git_dir: &Path,
    commit: &GitObjectId,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<SizedEntry>, GitError> {
    let repository = KbRepository {
        git_dir,
        work_tree: None,
        programs: Programs::Checked,
    };
    let args = ["ls-tree", "-r", "-l", "-z", "--full-tree", commit.as_str()];
    let output = read(executable, repository, &args, &[], budgets, cancelled)?;
    let mut entries = Vec::new();
    for record in output.split(|&b| b == 0).filter(|r| !r.is_empty()) {
        let line = std::str::from_utf8(record).map_err(|_| GitError::Malformed("tree path"))?;
        let (meta, path) = line
            .split_once('\t')
            .ok_or(GitError::Malformed("ls-tree entry"))?;
        let mut fields = meta.split_whitespace();
        let (_, kind, id, size) = (fields.next(), fields.next(), fields.next(), fields.next());
        if kind != Some("blob") {
            continue;
        }
        let id = id.ok_or(GitError::Malformed("ls-tree entry"))?;
        let size = size
            .and_then(|s| s.parse().ok())
            .ok_or(GitError::Malformed("ls-tree size"))?;
        entries.push(SizedEntry {
            path: path.to_owned(),
            id: id.to_owned(),
            size,
        });
    }
    Ok(entries)
}

/// The blob ID Git would store for each work-tree file (`hash-object
/// --stdin-paths`, with the repository's filters, writing nothing). Paths
/// are relative to the top of `work_tree`.
#[expect(
    clippy::map_err_ignore,
    reason = "Utf8Error only carries a byte offset; the refusal names the field that was not UTF-8"
)]
pub fn gate_hash_paths(
    executable: &GitExecutable<'_>,
    git_dir: &Path,
    work_tree: &Path,
    programs: Programs,
    paths: &[String],
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<String>, GitError> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let mut input = Vec::new();
    for path in paths {
        if path.contains('\n') {
            return Err(GitError::Malformed("path holds a line break"));
        }
        input.extend_from_slice(path.as_bytes());
        input.push(b'\n');
    }
    let repository = KbRepository {
        git_dir,
        work_tree: Some(work_tree),
        programs,
    };
    let args = ["hash-object", "--stdin-paths"];
    let output = read(executable, repository, &args, &input, budgets, cancelled)?;
    let text = std::str::from_utf8(&output).map_err(|_| GitError::Malformed("hash-object"))?;
    let ids: Vec<String> = text.lines().map(str::to_owned).collect();
    if ids.len() != paths.len() || ids.iter().any(|id| object_id(id).is_none()) {
        return Err(GitError::Malformed("hash-object answer count"));
    }
    Ok(ids)
}

/// Hash the exact bytes already read, in this repository's object format.
/// No second file read, work-tree attributes or object-store write.
pub fn kb_blob_id(
    executable: &GitExecutable<'_>,
    git_dir: &Path,
    bytes: &[u8],
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<GitObjectId, GitError> {
    let repository = KbRepository {
        git_dir,
        work_tree: None,
        programs: Programs::Checked,
    };
    let args = ["hash-object", "--stdin", "--no-filters"];
    let output = read(executable, repository, &args, bytes, budgets, cancelled)?;
    std::str::from_utf8(&output)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .and_then(object_id)
        .ok_or(GitError::Malformed("hash-object answer"))
}

/// The blob ID Git would store for `bytes` at `path` of the work tree
/// (`hash-object --stdin --path`, applying that path's filters and writing
/// nothing). `writfold kb edit` records the before and after blob of each
/// file it edits this way.
pub fn edit_hash_bytes(
    executable: &GitExecutable<'_>,
    git_dir: &Path,
    work_tree: &Path,
    path: &str,
    bytes: &[u8],
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<String, GitError> {
    if path.is_empty() || path.contains(['\n', '\0']) {
        return Err(GitError::Malformed("unusable path for hash-object"));
    }
    let repository = KbRepository {
        git_dir,
        work_tree: Some(work_tree),
        programs: Programs::Checked,
    };
    let named = format!("--path={path}");
    let args = ["hash-object", "--stdin", named.as_str()];
    let output = read(executable, repository, &args, bytes, budgets, cancelled)?;
    #[expect(
        clippy::map_err_ignore,
        reason = "GitError::Malformed names the command; a Utf8Error carries nothing more to report"
    )]
    let text = std::str::from_utf8(&output).map_err(|_| GitError::Malformed("hash-object"))?;
    let id = text.trim_end();
    if object_id(id).is_none() {
        return Err(GitError::Malformed("hash-object answer"));
    }
    Ok(id.to_owned())
}

/// Add a detached worktree of `commit` at `destination`, which must not
/// exist, with every file checked out.
pub fn gate_worktree_add(
    executable: &GitExecutable<'_>,
    git_dir: &Path,
    destination: &Path,
    commit: &GitObjectId,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<(), GitError> {
    if destination.exists() {
        return Err(GitError::UnsupportedProfile("worktree already exists"));
    }
    let target = destination
        .to_str()
        .ok_or(GitError::UnsupportedProfile("non-UTF-8 worktree path"))?;
    let repository = KbRepository {
        git_dir,
        work_tree: None,
        programs: Programs::Checked,
    };
    let args = [
        "worktree",
        "add",
        "--quiet",
        "--detach",
        target,
        commit.as_str(),
    ];
    // `worktree add` gives the new tree the sparse checkout of the tree it
    // was started from. This one is for a command that must see every
    // file of the commit, so its checkout is told to leave nothing out.
    // The setting is the call's own; the person's stand as they are.
    let full = [("core.sparseCheckout", "false")];
    write_set(
        executable,
        repository,
        (&full, &args),
        &[],
        budgets,
        cancelled,
    )?;
    Ok(())
}

/// Remove a worktree [`gate_worktree_add`] created, with its metadata; one
/// whose directory is gone too, and no other entry.
pub fn gate_worktree_remove(
    executable: &GitExecutable<'_>,
    git_dir: &Path,
    destination: &Path,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<(), GitError> {
    let target = destination
        .to_str()
        .ok_or(GitError::UnsupportedProfile("non-UTF-8 worktree path"))?;
    let repository = KbRepository {
        git_dir,
        work_tree: None,
        programs: Programs::Checked,
    };
    let args = ["worktree", "remove", "--force", "--force", target];
    write(executable, repository, &args, &[], budgets, cancelled)?;
    Ok(())
}

/// What a revision's merge base with a commit is, from local objects only
/// (#507). Exactly one commit answers, or the reason it does not.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MergeBase {
    /// The one merge base.
    One(GitObjectId),
    /// The revision names no commit here.
    Unknown,
    /// More than one merge base (a criss-cross history).
    Several(usize),
    /// No common history.
    None,
    /// No common history found, and the repository is a shallow clone: the
    /// history that would show it is cut.
    Shallow,
}

/// The merge base of `revision` and `commit` (`merge-base --all`), nothing
/// fetched. `revision` must not start with `-`.
pub fn gate_merge_base(
    executable: &GitExecutable<'_>,
    git_dir: &Path,
    revision: &str,
    commit: &GitObjectId,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<MergeBase, GitError> {
    if revision.starts_with('-') || revision.is_empty() {
        return Ok(MergeBase::Unknown);
    }
    let repository = KbRepository {
        git_dir,
        work_tree: None,
        programs: Programs::Checked,
    };
    let spec = format!("{revision}^{{commit}}");
    let resolved = ["rev-parse", "--verify", "--quiet", spec.as_str()];
    let named = match read(executable, repository, &resolved, &[], budgets, cancelled) {
        Ok(out) => String::from_utf8_lossy(&out).trim().to_owned(),
        Err(GitError::Process(crate::process::ProcessError::Command {
            status: Some(1), ..
        })) => return Ok(MergeBase::Unknown),
        Err(error) => return Err(error),
    };
    if object_id(&named).is_none() {
        return Ok(MergeBase::Unknown);
    }
    let args = ["merge-base", "--all", named.as_str(), commit.as_str()];
    let found = match read(executable, repository, &args, &[], budgets, cancelled) {
        Ok(out) => String::from_utf8_lossy(&out).into_owned(),
        Err(GitError::Process(crate::process::ProcessError::Command {
            status: Some(1), ..
        })) => String::new(),
        Err(error) => return Err(error),
    };
    let ids: Vec<&str> = found.split_whitespace().collect();
    match ids.as_slice() {
        [] => {
            let shallow = ["rev-parse", "--is-shallow-repository"];
            let out = read(executable, repository, &shallow, &[], budgets, cancelled)?;
            let cut = String::from_utf8_lossy(&out).trim() == "true";
            Ok(if cut {
                MergeBase::Shallow
            } else {
                MergeBase::None
            })
        }
        [one] => Ok(object_id(one).map_or(MergeBase::Unknown, MergeBase::One)),
        many => Ok(MergeBase::Several(many.len())),
    }
}
