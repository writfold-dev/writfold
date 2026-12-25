//! The repositories inside a work folder (#1293). A command may write the
//! folder, and a repository's hooks and configuration name programs that the
//! operator's next `git` there would run, so each `.git`, `.writfold` and
//! bare repository below it is bound read-only. They are read off the
//! inventory, which does not descend what Git ignores: there only the
//! folder itself and its direct children are looked at.
//!
//! In the work tree itself (#1337) each `.git` of a repository nested in it
//! that Git does not ignore is bound read-only too. One under a folder Git
//! ignores is where builds and tests leave their small repositories: it
//! stays writable, and a change of what it runs is told as a violation.
use super::inventory::{self, Inventory, LIMIT};
use super::unknown::Why;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use writfold_runtime::contain::sandbox::Folders;

/// What a look through a folder found.
#[derive(Debug, Default)]
pub struct Repos {
    /// What stays read-only, the outermost only.
    pub keep: Vec<PathBuf>,
    /// The repositories below the folder, its own not counted.
    pub count: u32,
    /// The look stopped at its bound, so there may be more.
    pub cut: bool,
}

/// Look through `folder`.
pub fn repositories(folder: &Path, kb: &Path) -> Repos {
    of(folder, &inventory::take(folder, kb))
}

/// The same from an inventory of `folder` already taken.
pub fn of(folder: &Path, held: &Inventory) -> Repos {
    let mut cut = matches!(held.why, Some(Why::Limit { .. }));
    let mut found = BTreeSet::new();
    let is_dir = |path: &Path| held.entries.get(path).is_some_and(|entry| entry.dir);
    for path in held.entries.keys() {
        let Some(name) = path.file_name() else {
            continue;
        };
        if name == ".git" || name == ".writfold" {
            found.insert(folder.join(path));
            // A link named `.git`: what it leads to is the state.
            if let Ok(real) = std::fs::canonicalize(folder.join(path))
                && real.starts_with(folder)
            {
                found.insert(real);
            }
        } else if name == "HEAD"
            && let Some(dir) = path.parent()
            && is_dir(&dir.join("objects"))
            && is_dir(&dir.join("refs"))
        {
            found.insert(folder.join(dir));
        }
    }
    let mut seen: usize = 0;
    for ignored in &held.left_out {
        let top = folder.join(ignored);
        let children = std::fs::read_dir(&top).into_iter().flatten().flatten();
        for dir in std::iter::once(top.clone()).chain(children.map(|child| child.path())) {
            seen = seen.saturating_add(1);
            if seen > LIMIT {
                cut = true;
                break;
            }
            let git = dir.join(".git");
            if std::fs::symlink_metadata(&git).is_ok() {
                found.insert(git);
            } else if writfold_runtime::contain::gitdir::is_git_state(&dir) {
                found.insert(dir);
            }
        }
    }
    // In order, a folder comes right before what is under it.
    let mut keep: Vec<PathBuf> = Vec::new();
    for path in found {
        if !keep.last().is_some_and(|over| path.starts_with(over)) {
            keep.push(path);
        }
    }
    let own = [folder.join(".git"), folder.join(".writfold")];
    let below = keep.iter().filter(|path| {
        !own.contains(path) && path.file_name().is_none_or(|name| name != ".writfold")
    });
    let count = u32::try_from(below.count()).unwrap_or(u32::MAX);
    Repos { keep, count, cut }
}

/// The `.git` of each repository nested in the work tree that the inventory
/// walked, which is every one Git does not ignore: a folder's, a file that
/// names one, or a link and what it leads to inside the tree.
fn nested(tree: &Path, held: &Inventory) -> Vec<PathBuf> {
    let own = tree.join(".git");
    let mut found = Vec::new();
    for path in held.entries.keys() {
        if path.file_name().is_none_or(|name| name != ".git") || *path == Path::new(".git") {
            continue;
        }
        let at = tree.join(path);
        if let Ok(real) = std::fs::canonicalize(&at)
            && real != at
            && real.starts_with(tree)
            && !real.starts_with(&own)
        {
            found.push(real);
        }
        if !at.starts_with(&own) {
            found.push(at);
        }
    }
    found
}

/// Keep the repositories nested in the work tree, for a command that may
/// write there, and watch those that stay writable.
pub fn protect(more: &mut Folders, tree: &Path, held: &Inventory) -> Watched {
    more.keep.extend(nested(tree, held));
    Watched::take(tree, held)
}

/// The files of a Git directory that name what Git runs.
const RUNS: [&str; 3] = ["config", "config.worktree", "commondir"];

/// The most of one such file that is compared.
const MOST: u64 = 256 * 1024;

/// What the repositories under ignored folders run, before a command.
#[derive(Debug, Default)]
pub struct Watched {
    tree: PathBuf,
    held: Vec<(PathBuf, BTreeMap<PathBuf, Vec<u8>>)>,
}

impl Watched {
    /// Look at each ignored folder of `held` and its direct children.
    fn take(tree: &Path, held: &Inventory) -> Self {
        let mut found = Vec::new();
        for ignored in held.left_out.iter().take(LIMIT) {
            let top = tree.join(ignored);
            let children = std::fs::read_dir(&top).into_iter().flatten().flatten();
            let dirs = std::iter::once(top.clone()).chain(children.map(|child| child.path()));
            for git in dirs.take(LIMIT).map(|dir| dir.join(".git")) {
                if std::fs::symlink_metadata(&git).is_ok_and(|meta| meta.is_dir()) {
                    let runs = runs(&git);
                    found.push((git, runs));
                }
            }
        }
        Self {
            tree: tree.to_owned(),
            held: found,
        }
    }

    /// The files, from the tree, that are new or say something else in a
    /// repository that is still there.
    pub fn changed(&self) -> Vec<PathBuf> {
        let mut changed = Vec::new();
        for (git, before) in &self.held {
            for (file, now) in runs(git) {
                if before.get(&file) != Some(&now)
                    && let Ok(from) = file.strip_prefix(&self.tree)
                {
                    changed.push(from.to_owned());
                }
            }
        }
        changed
    }
}

/// Each file of [`RUNS`] and each hook of `git`, with what it says: the
/// bytes of a file, the target of a link.
fn runs(git: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let hooks = std::fs::read_dir(git.join("hooks"));
    let hooks = hooks
        .into_iter()
        .flatten()
        .flatten()
        .map(|hook| hook.path());
    let files = RUNS.iter().map(|name| git.join(name)).chain(hooks);
    files
        .filter_map(|file| {
            let meta = std::fs::symlink_metadata(&file).ok()?;
            let said = if meta.is_symlink() {
                std::fs::read_link(&file).ok()?.into_os_string().into_vec()
            } else if meta.is_file() {
                let mut said = Vec::new();
                let open = std::fs::File::open(&file).ok()?;
                open.take(MOST).read_to_end(&mut said).ok()?;
                said.extend(meta.len().to_le_bytes());
                said
            } else {
                return None;
            };
            Some((file, said))
        })
        .collect()
}

/// Under a command that failed on a repository that is kept, why.
pub fn note(failed: bool, tree: &Path, kept: &[PathBuf], text: &mut String) {
    let kept = kept.iter().filter(|_| failed);
    let named = (kept.filter_map(|at| at.strip_prefix(tree).ok()))
        .find(|from| text.contains(&*from.to_string_lossy()));
    if let Some(from) = named {
        let from = from.display();
        text.push_str(&format!(
            "\nnote: {from} is read-only in the sandbox, as the work tree's own .git is, and the folders above it stay in place; next: to commit or re-clone there, do it under a folder Git ignores, or ask for `outside`\n"
        ));
    }
}

#[cfg(test)]
mod tests;
