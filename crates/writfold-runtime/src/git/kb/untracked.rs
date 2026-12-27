//! Expand untracked directories (`? dir/`) from `git status --untracked-files=normal`
//! to the exact path set of `--untracked-files=all` (#1781).
use super::super::kb_spawn::read;
use super::super::{GitBudgets, GitError, GitExecutable};
use super::{KbRepository, utf8};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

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
