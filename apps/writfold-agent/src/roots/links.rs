//! A command finds by a name what the operator's shell finds (#1112): the
//! sandbox's `PATH` keeps the operator's order, it has the folder links the
//! shown programs go through, such as a tool manager's `current`, and a name
//! that gets another file inside is said so.
use super::{Roots, offer};
use std::path::{Component, Path, PathBuf};

/// Links followed for one program, and entries looked at in one folder.
const HOPS: usize = 8;
const ENTRIES: usize = 512;

/// `path` with its folders in the order the operator's `PATH` names them,
/// those it does not name after them in the order they were.
pub fn ordered(path: &[PathBuf], operator: &[PathBuf]) -> Vec<PathBuf> {
    let operator: Vec<PathBuf> = operator.iter().map(|dir| real(dir)).collect();
    let mut all = path.to_vec();
    all.sort_by_key(|dir| {
        let dir = real(dir);
        let at = operator.iter().position(|named| *named == dir);
        at.unwrap_or(operator.len())
    });
    all
}

fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// The folder links on the way of the programs in `path` that lead to what
/// is bound, each with where it leads now. Only under `home`: what is
/// outside it the sandbox has already. A link shows nothing that was not
/// bound.
pub fn folder_links(path: &[PathBuf], bound: &[PathBuf], home: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut links = Vec::new();
    let entries = |dir: &PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten();
    for dir in path.iter().filter(|dir| dir.starts_with(home)) {
        for entry in entries(dir).take(ENTRIES) {
            follow(&entry.path(), (bound, home), &mut links);
        }
    }
    links.sort();
    links.dedup();
    links
}

/// The folder links one program goes through, into `links`.
fn follow(file: &Path, (bound, home): (&[PathBuf], &Path), links: &mut Vec<(PathBuf, PathBuf)>) {
    let mut at = file.to_owned();
    for _ in 0..HOPS {
        let Ok(to) = std::fs::read_link(&at) else {
            return;
        };
        let Some(parent) = at.parent() else { return };
        at = real(parent).join(to);
        // Each folder on the way of what it names, from the top.
        let mut walked = PathBuf::new();
        for part in at.parent().into_iter().flat_map(Path::components) {
            match part {
                Component::ParentDir => {
                    walked = real(&walked);
                    walked.pop();
                }
                Component::CurDir => {}
                Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                    walked.push(part);
                }
            }
            let linked = std::fs::symlink_metadata(&walked).is_ok_and(|meta| meta.is_symlink());
            if !linked {
                continue;
            }
            let leads = real(&walked);
            let shown = |folder: &PathBuf| leads.starts_with(folder) || folder.starts_with(&leads);
            // One inside a bound folder is there already.
            let there = bound.iter().any(|folder| walked.starts_with(folder));
            if walked.starts_with(home) && !there && bound.iter().any(shown) {
                links.push((walked.clone(), leads.clone()));
            }
            walked = leads;
        }
    }
}

/// The first program called `name` in `dirs`.
fn first(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    crate::tools::run::sandbox::find(name, dirs)
}

/// Whether a command can run `file`: it is not under `home`, or what it
/// names is under a bound folder or file.
fn seen(file: &Path, bound: &[PathBuf], home: &Path) -> bool {
    let file = real(file);
    !file.starts_with(home) || bound.iter().any(|shown| file.starts_with(shown))
}

/// What to say when a command that starts `name` gets another file than the
/// operator's shell does, because theirs is not shown.
pub fn other(
    name: &str,
    (operator, inside): (&[PathBuf], &[PathBuf]),
    (bound, home): (&[PathBuf], &Path),
) -> Option<(PathBuf, PathBuf)> {
    let theirs = first(name, operator)?;
    if seen(&theirs, bound, home) {
        return None;
    }
    let seen_in = |dir: &PathBuf| {
        first(name, std::slice::from_ref(dir)).filter(|file| seen(file, bound, home))
    };
    let got = inside.iter().find_map(seen_in)?;
    (real(&got) != real(&theirs)).then_some((theirs, got))
}

impl Roots {
    /// What the shared sandbox binds.
    pub fn tools(&self) -> writfold_runtime::contain::Tools {
        // A library file that is gone, or has become a link elsewhere,
        // is not bound; the next start asks about what is new.
        let bind: Vec<PathBuf> = (self.bind.iter())
            .filter(|path| !offer::named_library(path) || offer::stands(path))
            .cloned()
            .collect();
        let path = ordered(&self.path, &operator_path());
        let links = home().map_or_else(Vec::new, |home| folder_links(&path, &bind, &home));
        writfold_runtime::contain::Tools {
            bind,
            masked: self.masked.clone(),
            path,
            env: self.env.clone(),
            links,
        }
    }

    /// The names among `names` that a command starts another file for than
    /// the operator's shell does: theirs, and what the command gets.
    pub fn others<'a>(&self, names: &[&'a str]) -> Vec<(&'a str, PathBuf, PathBuf)> {
        let Some(home) = home() else {
            return Vec::new();
        };
        let operator = operator_path();
        let tools = self.tools();
        let inside = crate::tools::run::sandbox::dirs(self);
        (names.iter())
            .filter_map(|name| {
                let found = other(name, (&operator, &inside), (&tools.bind, &home))?;
                Some((*name, found.0, found.1))
            })
            .collect()
    }
}

fn operator_path() -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).collect()
}

/// The operator's home folder, resolved.
fn home() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(std::fs::canonicalize(&home).unwrap_or(home))
}

#[cfg(test)]
mod tests;
