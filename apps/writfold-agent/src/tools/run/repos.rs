//! The repositories inside a work folder (#1293). A command may write the
//! folder, and a repository's hooks and configuration name programs that the
//! operator's next `git` there would run, so each `.git`, `.writfold` and
//! bare repository below it is bound read-only. They are read off the
//! inventory, which does not descend what Git ignores: there only the
//! folder itself and its direct children are looked at.
use super::inventory::{self, Inventory, LIMIT};
use super::unknown::Why;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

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

#[cfg(test)]
mod tests;
