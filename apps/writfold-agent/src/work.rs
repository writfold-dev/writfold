//! Work folders as the host sees them (#1293): the list the tools take as
//! the work tree, and what is found about a folder before the engine
//! decides (`native::approval::{workable, grants_work}`). Folders are
//! canonical, so a link is judged by where it leads.
use crate::roots::{Roots, signin};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use writfold_harness::event::{WorkAsk, WorkBy, WorkPlace};
use writfold_runtime::contain::holds_home;

/// The session's work folders, shared by its tools. The engine says what
/// they are.
#[derive(Clone, Debug, Default)]
pub struct Folders(Arc<Mutex<Vec<PathBuf>>>);

impl Folders {
    pub fn set(&self, folders: &[String]) {
        *self.lock() = folders.iter().map(PathBuf::from).collect();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<PathBuf>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn list(&self) -> Vec<PathBuf> {
        self.lock().clone()
    }

    /// The work folder that holds `path`, a canonical one, the innermost.
    pub fn holding(&self, path: &Path) -> Option<PathBuf> {
        let folders = self.list();
        (folders.into_iter())
            .filter(|folder| path.starts_with(folder))
            .max_by_key(|folder| folder.as_os_str().len())
    }

    /// The work folder an absolute `subject` names a path in, links
    /// followed as far as the path exists.
    pub fn named(&self, subject: &str) -> Option<PathBuf> {
        let path = Path::new(subject);
        let real = (path.ancestors()).find_map(|at| std::fs::canonicalize(at).ok())?;
        (path.is_absolute()).then(|| self.holding(&real)).flatten()
    }
}

/// What the host finds about `folder`, a canonical path.
pub fn place(folder: &Path, tree: &Path, home: Option<&Path>, roots: &Roots) -> WorkPlace {
    let tree = std::fs::canonicalize(tree).unwrap_or_else(|_| tree.to_owned());
    let places = signin::places(home, &roots.signin);
    WorkPlace {
        holds_home: holds_home(folder, home),
        holds_tree: tree.starts_with(folder),
        // With the operator's file unread, what they added is unknown.
        sign_in: roots.problem.is_some() || signin::holds_signin(folder, &places),
        tool_root: roots
            .tools()
            .bind
            .iter()
            .any(|root| folder.starts_with(root)),
    }
}

/// `named` as the operator typed it: `~` is the home folder and a relative
/// path starts at `cwd`.
fn resolved(named: &str, cwd: &Path, home: Option<&Path>) -> Result<PathBuf, String> {
    let path = match named.strip_prefix("~/") {
        Some(rest) => home.ok_or("the home folder is unknown")?.join(rest),
        None if named == "~" => home.ok_or("the home folder is unknown")?.to_owned(),
        None => cwd.join(named),
    };
    let real = std::fs::canonicalize(&path).map_err(|why| format!("{named}: {why}"))?;
    if !real.is_dir() {
        return Err(format!("{named} is not a folder"));
    }
    Ok(real)
}

/// The ask to make `named` a work folder.
pub fn added(
    named: &str,
    by: WorkBy,
    (cwd, home, roots): (&Path, Option<&Path>, &Roots),
) -> Result<WorkAsk, String> {
    let real = resolved(named, cwd, home)?;
    let path = real.to_str().ok_or_else(|| format!("{named}: not text"))?;
    Ok(WorkAsk::Add {
        path: path.to_owned(),
        place: place(&real, cwd, home, roots),
        by,
    })
}

/// What the words after `/work` ask.
pub fn typed(words: &str, at: (&Path, Option<&Path>, &Roots)) -> Result<WorkAsk, String> {
    let words = words.trim();
    if words.is_empty() {
        return Ok(WorkAsk::List);
    }
    if let Some(number) = words.strip_prefix("drop ") {
        let id = number.trim().parse();
        return (id.map(|id| WorkAsk::Drop { id }))
            .map_err(|why| format!("/work drop {number}: a number is needed ({why})"));
    }
    added(words, WorkBy::Typed, at)
}

/// The asks that drop the folders of a resumed session which no longer
/// lead where they did, or may no longer be work folders.
pub fn gone(
    folders: &[String],
    (cwd, home, roots): (&Path, Option<&Path>, &Roots),
) -> Vec<WorkAsk> {
    let stale = |folder: &&String| {
        let same = std::fs::canonicalize(folder).is_ok_and(|real| real == Path::new(folder));
        let place = place(Path::new(folder), cwd, home, roots);
        !same || !writfold_core::native::approval::workable(place)
    };
    (folders.iter().filter(stale))
        .map(|path| WorkAsk::Gone { path: path.clone() })
        .collect()
}

#[cfg(test)]
mod tests;
