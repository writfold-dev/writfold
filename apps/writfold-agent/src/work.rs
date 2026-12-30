//! Work folders as the host sees them (#1293): the list the tools take as
//! the work tree, and what is found about a folder before the engine
//! decides (`native::approval::{workable, grants_work}`). Folders are
//! canonical, so a link is judged by where it leads.
use crate::roots::{Roots, signin};
use crate::tools::run::repositories;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use writfold_core::native::approval::workable;
use writfold_harness::event::{WorkAsk, WorkBy, WorkPlace};
use writfold_runtime::contain::holds_home;

/// The session's work folders, shared by its tools. The engine says what
/// they are.
#[derive(Clone, Debug, Default)]
pub struct Folders(Arc<Mutex<Vec<PathBuf>>>, Arc<Mutex<Vec<String>>>);

/// The session's read-only shown folders (#1313), shared with `worktree` so
/// it can create a worktree beside a shown repository without making the
/// repository writable.
#[derive(Clone, Debug, Default)]
pub struct ShownFolders(Arc<Mutex<Vec<PathBuf>>>);

impl ShownFolders {
    pub fn set(&self, folders: &[String]) {
        let mut guard = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = folders.iter().map(PathBuf::from).collect();
    }

    pub fn list(&self) -> Vec<PathBuf> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl Folders {
    pub fn set(&self, folders: &[String]) {
        // Adding a folder is when the host may trust its repository
        // (`writfold_runtime::git::host`); one fenced before keeps that.
        for folder in folders {
            writfold_runtime::git::host::fence(Path::new(folder), true);
        }
        *self.lock() = folders.iter().map(PathBuf::from).collect();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<PathBuf>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Take `folder` out of the list, and keep it for the engine to be told.
    pub fn lose(&self, folder: &Path) {
        self.lock().retain(|held| held != folder);
        let mut lost = self
            .1
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        lost.push(folder.display().to_string());
    }

    /// The folders lost and not yet told to the engine.
    pub fn pending(&self) -> Vec<String> {
        self.1
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// The folders lost since the last time.
    pub fn lost(&self) -> Vec<String> {
        std::mem::take(
            &mut *self
                .1
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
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
        let (there, real) =
            (path.ancestors()).find_map(|at| Some((at, std::fs::canonicalize(at).ok()?)))?;
        // A `..` after a part that is not there leads nobody knows where.
        let rest = path.strip_prefix(there).ok()?;
        let climbs = rest.components().any(|part| part == Component::ParentDir);
        (path.is_absolute() && !climbs)
            .then(|| self.holding(&real))
            .flatten()
    }
}

/// Whether `path`, a canonical one, is or lies in what no tool may write:
/// Git's state by name or by what it holds, `.writfold/`, or a KB apart from
/// the tree. Judged over the whole path, so no choice of work folder moves it.
pub fn reserved(path: &Path, tree: &Path, kb: &Path) -> bool {
    let kept = |at: &Path| {
        at.file_name()
            .is_some_and(|name| name == ".git" || name == ".writfold")
            || writfold_runtime::contain::gitdir::is_git_state(at)
    };
    path.ancestors().any(kept) || (kb != tree && path.starts_with(kb))
}

/// Whether `path`, a canonical one, lies in what Core and the host write as
/// evidence: `runs/` of the KB, wherever the KB lies.
pub fn evidence(path: &Path, kb: &Path) -> bool {
    path.starts_with(kb.join("runs"))
}

/// What a file tool is told when asked to change [`evidence`].
pub fn evidence_refusal(subject: &str) -> String {
    format!(
        "refused: {subject} is a run's record (statements, receipts, plan, attempts), which only Core and the host write. next: record it with the `kb` tool (`gate attest`, `gate waive`, `gate cover`, `plan skip`, `checkpoint`); if the file itself must change, ask the operator"
    )
}

/// Where a session is, for what is found about a folder.
#[derive(Clone, Copy)]
pub struct Session<'a> {
    pub tree: &'a Path,
    pub kb: &'a Path,
    pub home: Option<&'a Path>,
    pub roots: &'a Roots,
}

/// What the host finds about `folder`, a canonical path, without looking
/// through it: the caller says whether that look was cut short.
pub fn place(folder: &Path, session: Session<'_>) -> WorkPlace {
    let Session {
        tree,
        kb,
        home,
        roots,
    } = session;
    let kb = std::fs::canonicalize(kb).unwrap_or_else(|_| kb.to_owned());
    let tree = std::fs::canonicalize(tree).unwrap_or_else(|_| tree.to_owned());
    let places = signin::places(home, &roots.signin);
    WorkPlace {
        holds_home: holds_home(folder, home),
        holds_tree: tree.starts_with(folder),
        // With the operator's file unread, what they added is unknown.
        sign_in: roots.problem.is_some() || signin::holds_signin(folder, &places),
        tool_root: (roots.tools().bind.iter())
            .any(|root| folder.starts_with(root) || root.starts_with(folder)),
        reserved: reserved(folder, &tree, &kb) || crate::roots::own::inside(folder, home),
        unlooked: false,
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
pub fn added(named: &str, by: WorkBy, session: Session<'_>) -> Result<WorkAsk, String> {
    let real = resolved(named, session.tree, session.home)?;
    let path = real.to_str().ok_or_else(|| format!("{named}: not text"))?;
    let mut found = place(&real, session);
    found.unlooked = workable(found) && repositories(&real, session.kb).cut;
    Ok(WorkAsk::Add {
        path: path.to_owned(),
        place: found,
        by,
    })
}

/// What the words after `/work` ask.
pub fn typed(words: &str, session: Session<'_>) -> Result<WorkAsk, String> {
    let words = words.trim();
    if words.is_empty() {
        return Ok(WorkAsk::List);
    }
    if let Some(number) = words.strip_prefix("drop ") {
        let id = number.trim().parse();
        return (id.map(|id| WorkAsk::Drop { id }))
            .map_err(|why| format!("/work drop {number}: a number is needed ({why})"));
    }
    added(words, WorkBy::Typed, session)
}

/// `/work DIR` is also the operator's yes to the repository there, when
/// the host runs no Git in it (`writfold_runtime::git::host`). The line to
/// show, and whether that was all the ask can do: the tree is no work folder.
pub fn used(ask: &WorkAsk, tree: &Path) -> (Option<String>, bool) {
    let WorkAsk::Add { path, place, .. } = ask else {
        return (None, false);
    };
    let tree = std::fs::canonicalize(tree).is_ok_and(|tree| tree == Path::new(path));
    let asked = (tree || workable(*place)) && writfold_runtime::git::host::trust(Path::new(path));
    let text = asked.then(|| format!("Writfold uses Git in {path} from now on, as you asked"));
    (text, asked && tree)
}

/// What is said of a folder taken as a work folder that holds a link on the
/// way to Writfold's own, as at a session's start: nothing when no command
/// can be held in the sandbox.
pub fn linked(ask: &WorkAsk, session: Session<'_>, contained: bool) -> Option<String> {
    let WorkAsk::Add { path, place, .. } = ask else {
        return None;
    };
    let held = workable(*place) && contained;
    let folder = held.then(|| PathBuf::from(path))?;
    crate::roots::own::linked(&[folder], session.home)
}

/// Whether a work folder is one no longer: gone, leading elsewhere, or a
/// place that may not be one now. Asked at a resume and before each command.
pub fn stale(folder: &Path, session: Session<'_>) -> bool {
    let same = std::fs::canonicalize(folder).is_ok_and(|real| real == folder);
    !same || !workable(place(folder, session))
}

/// The asks that drop the stale folders of a resumed session.
pub fn gone(folders: &[String], session: Session<'_>) -> Vec<WorkAsk> {
    (folders.iter())
        .filter(|folder| stale(Path::new(folder), session))
        .map(|path| WorkAsk::Gone { path: path.clone() })
        .collect()
}

#[cfg(test)]
mod tests;
