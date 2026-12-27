//! Expand untracked directories (`? dir/`) from `git status --untracked-files=normal`
//! to the exact path set of `--untracked-files=all` (#1781).
use super::super::kb_spawn::read;
use super::super::{GitBudgets, GitError, GitExecutable};
use super::{KbDirty, KbRepository, KbStatus, ahead_behind, object_id, utf8};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub(super) fn parse_status_split(output: &[u8]) -> Result<(KbStatus, Vec<String>), GitError> {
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

/// Git's `--untracked-files=normal` omits untracked files inside a directory
/// that replaces a tracked file of the same name (`1 .D ... 000000 path`);
/// `--untracked-files=all` reports them. Collect such directories so they
/// expand with exact parity (#1781).
pub(super) fn append_replaced_dirs(
    work_tree: Option<&Path>,
    dirty: &[KbDirty],
    untracked_dirs: &mut Vec<String>,
) {
    let Some(work_tree) = work_tree else {
        return;
    };
    for entry in dirty {
        if entry.mode != Some(0) {
            continue;
        }
        let abs = work_tree.join(&entry.path);
        if abs
            .symlink_metadata()
            .is_ok_and(|meta| meta.file_type().is_dir())
            && !abs.join(".git").exists()
        {
            let dir = format!("{}/", entry.path);
            if !untracked_dirs.contains(&dir) {
                untracked_dirs.push(dir);
            }
        }
    }
}

/// When the repository has no ignore or sparse-checkout files, walk in-process
/// with zero extra Git starts; if any `.gitignore`, `.git/info/exclude` rule,
/// or sparse-checkout file is present, delegate to one `git ls-files --others
/// --exclude-standard`.
pub(super) fn expand_untracked_dirs(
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
