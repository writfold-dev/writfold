//! The one classifier of paths (#1350): where a path lies, with every link
//! followed. What it cannot read is the farthest it could be.
use crate::roots::Shared;
use crate::roots::signin;
use crate::tools::CoreTools;
use crate::trees::Trees;
use crate::work::Folders;
use std::path::{Component, Path, PathBuf};
use writfold_harness::id::AgentId;
use writfold_harness::wants::{At, Places};

/// `path` with its links followed as far as it exists; `None` when a part
/// that is not there is climbed out of, or a link leads nowhere.
pub(crate) fn followed(path: &Path) -> Option<PathBuf> {
    let (there, real) =
        (path.ancestors()).find_map(|at| Some((at, std::fs::canonicalize(at).ok()?)))?;
    let rest = path.strip_prefix(there).ok()?;
    let mut parts = rest.components();
    if parts.any(|part| part == Component::ParentDir) {
        return None;
    }
    let first = rest.components().next();
    if first.is_some_and(|first| there.join(first).symlink_metadata().is_ok()) {
        return None;
    }
    // Joining nothing would end a file's path with `/`.
    Some(match rest.as_os_str().is_empty() {
        true => real,
        false => real.join(rest),
    })
}

/// Whether `path`, in the tree or work folder `root`, is what no tool may
/// write. A child's tree lies under `.git`, so only what is below the root
/// counts.
fn reserved_within(path: &Path, root: &Path, kb: Option<&Path>) -> bool {
    let below = path.strip_prefix(root).unwrap_or(path);
    let named = below.components().any(|part| {
        let name = part.as_os_str();
        name == ".git" || name == ".writfold"
    });
    let held = (path.ancestors())
        .take_while(|at| *at != root)
        .any(writfold_runtime::contain::gitdir::is_git_state);
    named || held || kb.is_some_and(|kb| path.starts_with(kb))
}

/// What the classifier reads of a session.
#[derive(Clone, Copy)]
pub(crate) struct Paths<'a> {
    pub tree: &'a Path,
    pub kb: &'a Path,
    pub work: &'a Folders,
    pub trees: &'a Trees,
    pub roots: &'a Shared,
    pub home: Option<&'a Path>,
}

/// Where `path`, a followed one, lies beyond every tree.
fn beyond(path: &Path, paths: Paths<'_>) -> At {
    if crate::work::reserved(path, paths.tree, paths.kb) {
        return At::Reserved;
    }
    far(path, paths)
}

/// The same for a path that is only read there.
fn far(path: &Path, paths: Paths<'_>) -> At {
    let home = paths.home;
    let added = paths.roots.now().signin;
    let whole = path == Path::new("/") || home.is_some_and(|home| path == home);
    if whole || signin::holds_signin(path, &signin::places(home, &added)) {
        At::Guarded
    } else {
        At::Beyond
    }
}

/// The place of `path` as the agent whose tree is `base` named it.
fn place(paths: Paths<'_>, base: &Path, path: &str) -> Option<(At, PathBuf, bool)> {
    let written = match (path.strip_prefix("~/"), paths.home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => base.join(path),
    };
    let real = followed(&written)?;
    let base = std::fs::canonicalize(base).ok()?;
    let tree = std::fs::canonicalize(paths.tree).ok()?;
    let kb = std::fs::canonicalize(paths.kb).ok()?;
    // A KB apart from the tree is reserved wherever it lies.
    let apart = (kb != tree).then_some(kb.as_path());
    let mut roots = paths.work.list();
    roots.push(base);
    let within = (roots.iter())
        .filter(|root| real.starts_with(root))
        .max_by_key(|root| root.as_os_str().len());
    let at = match within {
        Some(root) if reserved_within(&real, root, apart) => At::Reserved,
        Some(_) => At::Tree,
        None => beyond(&real, paths),
    };
    let inside = within.is_some();
    Some((at, real, inside))
}

pub(crate) fn parts(path: &Path) -> Vec<String> {
    (path.components())
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

impl Places for Paths<'_> {
    fn path(&self, agent: AgentId, path: &str) -> (At, Vec<String>) {
        let found =
            (self.trees.root(agent, self.tree).ok()).and_then(|base| place(*self, &base, path));
        match found {
            Some((at, real, _)) => (at, parts(&real)),
            None => (At::Guarded, vec![path.to_owned()]),
        }
    }

    fn reading(&self, agent: AgentId, path: &str) -> (At, Vec<String>) {
        let found =
            (self.trees.root(agent, self.tree).ok()).and_then(|base| place(*self, &base, path));
        match found {
            Some((At::Reserved, real, false)) => (far(&real, *self), parts(&real)),
            _ => self.path(agent, path),
        }
    }
}

impl CoreTools {
    fn classified<T>(&self, read: impl FnOnce(Paths<'_>) -> T) -> T {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        read(Paths {
            home: home.as_deref(),
            tree: &self.run.tree,
            kb: &self.run.kb,
            work: &self.run.work,
            trees: &self.trees,
            roots: &self.run.roots,
        })
    }
}

impl Places for CoreTools {
    fn path(&self, agent: AgentId, path: &str) -> (At, Vec<String>) {
        self.classified(|paths| paths.path(agent, path))
    }

    fn reading(&self, agent: AgentId, path: &str) -> (At, Vec<String>) {
        self.classified(|paths| paths.reading(agent, path))
    }
}

#[cfg(test)]
mod tests;
