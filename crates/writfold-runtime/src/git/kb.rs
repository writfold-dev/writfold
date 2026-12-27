//! Supervised reads for the KB v1 continuity verbs (`writfold-kb`).
//!
//! These run against the user's own repository, like the trial profile:
//! ordinary configuration, packs and linked worktrees are accepted, and the
//! user is assumed not to race Writfold or to be hostile. Every command goes
//! through the same closed environment and process supervision as the other
//! native reads. Work-tree commands (`status`, `ls-files`, `log`) run with the
//! work tree as their directory, so pathspecs and paths are relative to the
//! top of the work tree. Nothing here writes, fetches or grants authority.
pub(super) use super::kb_spawn::{read, write, write_set};
use super::start::Programs;
use super::{GitBudgets, GitError, GitExecutable};
use crate::process;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use writfold_domain::{GitObjectFormat, GitObjectId};

static STATUSES: AtomicU64 = AtomicU64::new(0);

/// How many `git status` runs of a KB or subject tree this process has
/// asked for, for a test that holds a command to one (#1228).
pub fn statuses_run() -> u64 {
    STATUSES.load(Ordering::Relaxed)
}

/// Where one read runs: the Git directory, and the work tree when the
/// command needs one.
#[derive(Clone, Copy, Debug)]
pub struct KbRepository<'a> {
    pub git_dir: &'a Path,
    pub work_tree: Option<&'a Path>,
    /// What the filters the configuration names get to do where the work
    /// tree is read: [`Programs::Off`] for the KB's own files,
    /// [`Programs::Checked`] where code is hashed as Git would store it.
    pub programs: Programs,
}

/// One `status --porcelain=v2` entry under the pathspec: a path that differs
/// from HEAD in the index or work tree, or is untracked.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KbDirty {
    pub path: String,
    /// The path a rename or copy came from, if any.
    pub origin: Option<String>,
    /// The mode Git would commit the work tree's file under (`mW`), by
    /// its own rule for a repository that does not trust the file
    /// system's modes or links; 0 when the file is gone. `None` for a
    /// path Git does not track.
    pub mode: Option<u32>,
}

/// HEAD and the dirty paths, from one spawn.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KbStatus {
    /// `None` before the first commit.
    pub head: Option<GitObjectId>,
    pub branch: Option<String>,
    /// The branch's upstream (`# branch.upstream`), when one is configured.
    pub upstream: Option<String>,
    /// Commits ahead of and behind the upstream (`# branch.ab`); `None`
    /// without an upstream, or when the one configured is gone.
    pub ab: Option<(u64, u64)>,
    pub dirty: Vec<KbDirty>,
}

/// One commit from `log`: id, committer date (`YYYY-MM-DD`) and subject.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KbCommit {
    pub id: String,
    pub date: String,
    pub subject: String,
}

pub(super) fn object_id(text: &str) -> Option<GitObjectId> {
    let format = match text.len() {
        40 => GitObjectFormat::Sha1,
        64 => GitObjectFormat::Sha256,
        _ => return None,
    };
    GitObjectId::new(format, text.to_owned()).ok()
}

/// `+A -B` from `# branch.ab`.
fn ahead_behind(text: &str) -> Option<(u64, u64)> {
    let (a, b) = text.split_once(' ')?;
    Some((
        a.strip_prefix('+')?.parse().ok()?,
        b.strip_prefix('-')?.parse().ok()?,
    ))
}

#[expect(
    clippy::map_err_ignore,
    reason = "Utf8Error only carries a byte offset; the refusal names the field that was not UTF-8"
)]
fn utf8(bytes: &[u8], what: &'static str) -> Result<String, GitError> {
    String::from_utf8(bytes.to_vec()).map_err(|_| GitError::Malformed(what))
}

/// `status --porcelain=v2 --branch -z --untracked-files=normal -- <pathspec>`,
/// expanding any untracked folder to the exact same path set as
/// `--untracked-files=all` (#1781). Using `normal` lets Git's untracked cache
/// skip walking every clean directory (e.g. hundreds of closed runs).
pub fn kb_status(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    pathspec: &str,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<KbStatus, GitError> {
    STATUSES.fetch_add(1, Ordering::Relaxed);
    let output = read(
        executable,
        repository,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=normal",
            "--no-renames",
            "--",
            pathspec,
        ],
        &[],
        budgets,
        cancelled,
    )?;
    let (mut status, untracked_dirs) = parse_status_split(&output)?;
    if !untracked_dirs.is_empty() {
        let expanded =
            expand_untracked_dirs(executable, repository, &untracked_dirs, budgets, cancelled)?;
        for path in expanded {
            status.dirty.push(KbDirty {
                path,
                origin: None,
                mode: None,
            });
        }
        status.dirty.sort_by(|a, b| a.path.cmp(&b.path));
    }
    Ok(status)
}

#[cfg(test)]
fn parse_status(output: &[u8]) -> Result<KbStatus, GitError> {
    parse_status_split(output).map(|(status, _)| status)
}

fn parse_status_split(output: &[u8]) -> Result<(KbStatus, Vec<String>), GitError> {
    let mut status = KbStatus {
        head: None,
        branch: None,
        upstream: None,
        ab: None,
        dirty: Vec::new(),
    };
    let mut untracked_dirs = Vec::new();
    let mut records = output.split(|&b| b == 0).filter(|r| !r.is_empty());
    while let Some(record) = records.next() {
        let line = utf8(record, "status entry")?;
        if let Some(oid) = line.strip_prefix("# branch.oid ") {
            status.head = object_id(oid);
        } else if let Some(name) = line.strip_prefix("# branch.head ") {
            status.branch = (name != "(detached)").then(|| name.to_owned());
        } else if let Some(name) = line.strip_prefix("# branch.upstream ") {
            status.upstream = Some(name.to_owned());
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            status.ab = ahead_behind(ab);
        } else if line.starts_with('#') || line.starts_with('!') {
            continue;
        } else if let Some(path) = line.strip_prefix("? ") {
            if path.ends_with('/') {
                untracked_dirs.push(path.to_owned());
            } else {
                status.dirty.push(KbDirty {
                    path: path.to_owned(),
                    origin: None,
                    mode: None,
                });
            }
        } else {
            // The work tree's mode is the last of the modes: `mH mI mW`,
            // or `m1 m2 m3 mW` for a path that is not merged.
            let (fields, mode, origin) = match line.as_bytes().first() {
                Some(b'1') => (8, 5, None),
                Some(b'2') => (9, 5, records.next().map(|o| utf8(o, "status origin"))),
                Some(b'u') => (10, 6, None),
                _ => return Err(GitError::Malformed("status entry")),
            };
            let path = line
                .splitn(fields + 1, ' ')
                .nth(fields)
                .ok_or(GitError::Malformed("status entry"))?;
            let mode = line.split(' ').nth(mode).unwrap_or_default();
            status.dirty.push(KbDirty {
                path: path.to_owned(),
                origin: origin.transpose()?,
                mode: Some(
                    u32::from_str_radix(mode, 8)
                        .map_err(|_not_octal| GitError::Malformed("status mode"))?,
                ),
            });
        }
    }
    Ok((status, untracked_dirs))
}

/// Expand untracked directories (`? dir/`) to the exact same path set as
/// `git status --untracked-files=all` (#1781). When the repository has no
/// ignore or sparse-checkout files, walk in-process with zero extra Git
/// starts; if any `.gitignore`, `.git/info/exclude` rule, or sparse-checkout
/// file is present, delegate to one `git ls-files --others --exclude-standard`.
fn expand_untracked_dirs(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    dirs: &[String],
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<String>, GitError> {
    if let Some(work_tree) = repository.work_tree
        && !repo_has_ignore_or_sparse(repository.git_dir, work_tree, dirs)
        && let Some(paths) = walk_untracked_dirs(work_tree, dirs)
    {
        return Ok(paths);
    }
    let mut args = vec!["ls-files", "-z", "--others", "--exclude-standard", "--"];
    args.extend(dirs.iter().map(String::as_str));
    let output = read(executable, repository, &args, &[], budgets, cancelled)?;
    let mut out = Vec::new();
    for record in output.split(|&b| b == 0).filter(|r| !r.is_empty()) {
        out.push(utf8(record, "untracked entry")?);
    }
    Ok(out)
}

fn repo_has_ignore_or_sparse(git_dir: &Path, work_tree: &Path, dirs: &[String]) -> bool {
    if work_tree.join(".gitignore").exists() || git_dir.join("info/sparse-checkout").exists() {
        return true;
    }
    if let Ok(exclude) = std::fs::read_to_string(git_dir.join("info/exclude"))
        && exclude.lines().any(|line| {
            let trimmed = line.trim();
            !trimmed.is_empty() && !trimmed.starts_with('#')
        })
    {
        return true;
    }
    // Check ancestor directories of every untracked folder for `.gitignore`.
    for dir in dirs {
        let mut cursor = work_tree.to_path_buf();
        for part in dir.trim_end_matches('/').split('/') {
            if cursor.join(".gitignore").exists() {
                return true;
            }
            cursor.push(part);
        }
    }
    false
}

/// Walk `dirs` under `work_tree`; returns `None` if a nested `.gitignore` or
/// non-UTF-8 / unreadable entry is encountered so the caller delegates to Git.
fn walk_untracked_dirs(work_tree: &Path, dirs: &[String]) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for dir in dirs {
        let rel = dir.trim_end_matches('/');
        let abs = work_tree.join(rel);
        if abs.join(".git").exists() {
            out.push(dir.clone());
            continue;
        }
        walk_dir(&abs, rel, &mut out)?;
    }
    Some(out)
}

fn walk_dir(abs: &Path, rel: &str, out: &mut Vec<String>) -> Option<()> {
    let mut entries: Vec<(String, PathBuf, std::fs::FileType)> = Vec::new();
    for entry in std::fs::read_dir(abs).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name().into_string().ok()?;
        if name == ".gitignore" {
            return None;
        }
        let kind = entry.file_type().ok()?;
        entries.push((name, entry.path(), kind));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path, kind) in entries {
        let child_rel = format!("{rel}/{name}");
        if kind.is_dir() {
            if path.join(".git").exists() {
                out.push(format!("{child_rel}/"));
            } else {
                walk_dir(&path, &child_rel, out)?;
            }
        } else {
            out.push(child_rel);
        }
    }
    Some(())
}

/// Tracked and untracked, not ignored, files under the pathspec, as
/// work-tree-relative paths in Git's order. A non-UTF-8 path is returned
/// lossily (with U+FFFD) so the caller can count it rather than lose it.
pub fn kb_ls_files(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    pathspec: &str,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<String>, GitError> {
    let output = read(
        executable,
        repository,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--deduplicate",
            "--",
            pathspec,
        ],
        &[],
        budgets,
        cancelled,
    )?;
    Ok(output
        .split(|&b| b == 0)
        .filter(|r| !r.is_empty())
        .map(|r| String::from_utf8_lossy(r).into_owned())
        .collect())
}

/// Untracked files under the pathspec that Git ignores (`ls-files --others
/// --ignored --exclude-standard`), as work-tree-relative paths in Git's
/// order: the files `kb_ls_files` leaves out by the repository's own
/// ignore rules (#218).
pub fn kb_ls_ignored(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    pathspec: &str,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<String>, GitError> {
    let output = read(
        executable,
        repository,
        &[
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--",
            pathspec,
        ],
        &[],
        budgets,
        cancelled,
    )?;
    Ok(output
        .split(|&b| b == 0)
        .filter(|r| !r.is_empty())
        .map(|r| String::from_utf8_lossy(r).into_owned())
        .collect())
}

/// Tracked files under the pathspec, staged additions included (`ls-files
/// --cached`), as work-tree-relative paths in Git's order: what a catalog
/// may read (#86). An untracked file is not listed.
pub fn kb_ls_tracked(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    pathspec: &str,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<String>, GitError> {
    let output = read(
        executable,
        repository,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--deduplicate",
            "--",
            pathspec,
        ],
        &[],
        budgets,
        cancelled,
    )?;
    Ok(output
        .split(|&b| b == 0)
        .filter(|r| !r.is_empty())
        .map(|r| String::from_utf8_lossy(r).into_owned())
        .collect())
}

/// Paths under the pathspec that differ between commits `old` and `new`
/// (`diff-tree -r --name-only -z --no-renames`), relative to the top of the
/// work tree. `None` when either commit is unknown to the repository.
pub fn kb_diff_tree(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    old: &str,
    new: &str,
    pathspec: &str,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Option<Vec<String>>, GitError> {
    if [old, new].iter().any(|id| object_id(id).is_none()) {
        return Ok(None);
    }
    let args = [
        "diff-tree",
        "-r",
        "--no-commit-id",
        "--name-only",
        "--no-renames",
        "-z",
        old,
        new,
        "--",
        pathspec,
    ];
    match read(executable, repository, &args, &[], budgets, cancelled) {
        Ok(output) => Ok(Some(
            output
                .split(|&b| b == 0)
                .filter(|r| !r.is_empty())
                .map(|r| String::from_utf8_lossy(r).into_owned())
                .collect(),
        )),
        Err(GitError::Process(process::ProcessError::Command { .. })) => Ok(None),
        Err(error) => Err(error),
    }
}

/// The full commit `spec` names, or `None` when it names none.
pub fn kb_commit(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    spec: &str,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Option<GitObjectId>, GitError> {
    let peeled = format!("{spec}^{{commit}}");
    let args = [
        "rev-parse",
        "--verify",
        "--quiet",
        "--end-of-options",
        &peeled,
    ];
    match read(executable, repository, &args, &[], budgets, cancelled) {
        Ok(output) => {
            let text = utf8(&output, "rev-parse output")?;
            Ok(object_id(text.trim_end()))
        }
        Err(GitError::Process(process::ProcessError::Command { .. })) => Ok(None),
        Err(error) => Err(error),
    }
}

/// `cat-file --batch-check` over object names such as `<commit>:<path>`:
/// each answer is the object id and type, or `None` when it is missing.
pub fn kb_batch_check(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    names: &[String],
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<Option<(GitObjectId, String)>>, GitError> {
    let mut input = Vec::new();
    for name in names {
        if name.contains('\n') {
            return Err(GitError::Malformed("object name holds a line break"));
        }
        input.extend_from_slice(name.as_bytes());
        input.push(b'\n');
    }
    let args = [
        "cat-file",
        "--batch-check=%(objectname) %(objecttype)",
        "--buffer",
    ];
    let output = read(executable, repository, &args, &input, budgets, cancelled)?;
    let text = utf8(&output, "batch-check output")?;
    let answers: Vec<_> = text
        .lines()
        .map(|line| {
            let mut parts = line.split(' ');
            match (parts.next().and_then(object_id), parts.next()) {
                (Some(id), Some(kind)) if !line.ends_with(" missing") => {
                    Some((id, kind.to_owned()))
                }
                _ => None,
            }
        })
        .collect();
    if answers.len() != names.len() {
        return Err(GitError::Malformed("batch-check answer count"));
    }
    Ok(answers)
}

/// Up to `limit` commits reachable from HEAD touching the pathspec, newest
/// first, optionally only those committed on or after `since` (a date).
pub fn kb_log(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    pathspec: &str,
    limit: usize,
    since: Option<&str>,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<KbCommit>, GitError> {
    let count = format!("--max-count={limit}");
    let after = since.map(|date| format!("--since={date}"));
    let mut args = vec![
        "log",
        "--no-color",
        "--format=%H%x1f%cs%x1f%s",
        count.as_str(),
    ];
    args.extend(after.as_deref());
    args.extend(["HEAD", "--", pathspec]);
    let output = read(executable, repository, &args, &[], budgets, cancelled)?;
    let text = utf8(&output, "log output")?;
    text.lines()
        .map(|line| {
            let mut parts = line.splitn(3, '\u{1f}');
            match (parts.next(), parts.next(), parts.next()) {
                (Some(id), Some(date), Some(subject)) => Ok(KbCommit {
                    id: id.to_owned(),
                    date: date.to_owned(),
                    subject: subject.to_owned(),
                }),
                _ => Err(GitError::Malformed("log entry")),
            }
        })
        .collect()
}

/// One repository configuration value (`config --get`), if set.
pub fn kb_config(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    key: &str,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Option<String>, GitError> {
    let args = ["config", "--get", "--end-of-options", key];
    match read(executable, repository, &args, &[], budgets, cancelled) {
        Ok(output) => Ok(Some(utf8(&output, "config value")?.trim_end().to_owned())),
        Err(GitError::Process(process::ProcessError::Command { .. })) => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests;
