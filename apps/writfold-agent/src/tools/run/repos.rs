//! The repositories inside a work folder (#1293). A command may write the
//! folder, and a repository's hooks and configuration name programs that the
//! operator's next `git` there would run, so each `.git`, `.writfold` and
//! bare repository below it is bound read-only. They are read off the
//! inventory, which does not descend what Git ignores: there only the
//! folder itself and its direct children are looked at.
//!
//! In the work tree itself (#1337) each repository nested in it that Git does
//! not ignore is kept too: its `.git`, a bare one, and the Git directory a
//! `.git` file names inside the tree. What a session has kept it keeps while
//! it exists. Under a folder Git ignores builds and tests leave small
//! repositories of their own: they stay writable, and a new or different
//! file that names what Git runs is told as a violation.
use super::inventory::{self, Inventory, LIMIT};
use super::unknown::Why;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::{Duration, Instant};
use writfold_runtime::contain::gitdir;
use writfold_runtime::contain::own::pinned;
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
            } else if gitdir::is_git_state(&dir) {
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

/// The most entries the look walks by itself, when the inventory stopped
/// before the end of the tree.
const WALK: usize = 1_000_000;

/// The most places one command keeps: each is a mount of its sandbox.
const MOST_KEPT: usize = 500;

/// The `.git` entries and the Git directories of the tree that the inventory
/// walked, which is every one Git does not ignore.
fn listed(tree: &Path, held: &Inventory) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for (path, entry) in &held.entries {
        match path.file_name() {
            Some(name) if name == ".git" => found.push(tree.join(path)),
            Some(name) if name == "HEAD" && !entry.dir => {
                let dir = path.parent().filter(|dir| !dir.as_os_str().is_empty());
                let dir = dir.map(|dir| tree.join(dir));
                found.extend(dir.filter(|dir| gitdir::is_git_state(dir)));
            }
            _ => {}
        }
    }
    found
}

/// The same by a walk of its own that stops at a Git directory and at what
/// Git ignores, for at most `most` entries; `true` when that was not all.
fn walked(tree: &Path, ignores: &dyn Fn(&Path) -> bool, most: usize) -> (Vec<PathBuf>, bool) {
    let mut found = Vec::new();
    let mut seen: usize = 0;
    let mut todo = vec![tree.to_owned()];
    while let Some(dir) = todo.pop() {
        if dir != tree && gitdir::is_git_state(&dir) {
            found.push(dir);
            continue;
        }
        for item in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            seen = seen.saturating_add(1);
            if seen > most {
                return (found, true);
            }
            let at = item.path();
            if item.file_name() == ".git" {
                found.push(at);
            } else if item.file_type().is_ok_and(|kind| kind.is_dir())
                && !at.strip_prefix(tree).is_ok_and(ignores)
            {
                todo.push(at);
            }
        }
    }
    (found, false)
}

/// The Git directory the `.git` file at `at` names, and the one it shares
/// by its `commondir`.
fn named(at: &Path) -> Vec<PathBuf> {
    let read = |file: &Path| {
        let meta = std::fs::symlink_metadata(file).ok()?;
        meta.is_file().then(|| std::fs::read_to_string(file).ok())?
    };
    let own = read(at).and_then(|text| {
        let to = text.strip_prefix("gitdir:")?.trim().to_owned();
        Some(at.parent()?.join(to))
    });
    let dir = own.clone().unwrap_or_else(|| at.to_owned());
    let shared = read(&dir.join("commondir")).map(|to| dir.join(to.trim()));
    own.into_iter().chain(shared).collect()
}

/// What is kept for the repositories `found` in the tree, its own `.git`
/// apart: each, and what a link among them or a `.git` file leads to, where
/// that lies in the tree and is a Git directory. One that leads anywhere
/// else keeps only the file that says so, so it cannot hold the tree.
fn kept_for(tree: &Path, found: Vec<PathBuf>) -> BTreeSet<PathBuf> {
    let own = tree.join(".git");
    let inside =
        |real: &PathBuf| real.starts_with(tree) && *real != tree && !real.starts_with(&own);
    let mut kept = BTreeSet::new();
    for at in found {
        let real = std::fs::canonicalize(&at).ok();
        let link = std::fs::symlink_metadata(&at).is_ok_and(|meta| meta.is_symlink());
        // A link is bound as what it leads to, so it is kept only as that.
        if !at.starts_with(&own) && (!link || real.as_deref().is_some_and(gitdir::is_git_state)) {
            kept.insert(at.clone());
        }
        let others = named(&at).into_iter();
        let led = others.filter_map(|to| std::fs::canonicalize(to).ok());
        let real = real.filter(|real| *real != at);
        kept.extend(
            (real.into_iter().chain(led)).filter(|to| inside(to) && gitdir::is_git_state(to)),
        );
    }
    kept
}

/// What a session keeps.
#[derive(Debug, Default)]
pub struct Kept {
    paths: BTreeSet<PathBuf>,
    /// The look at the start had no list of what Git ignores, and that has
    /// not been said.
    unlisted: bool,
}

/// The repositories a session keeps.
pub type Session = Arc<Mutex<Kept>>;

/// At a session's start: what is there is remembered before anything of the
/// session can write an ignore rule over it (#1337). The look runs beside the
/// start, which it would otherwise hold up; it has `session` before this
/// returns, and no tool of the session runs before it gives it back
/// ([`settled`]).
pub fn remember(tree: &Path, kb: &Path, session: &Session) {
    let (tree, kb, session) = (tree.to_owned(), kb.to_owned(), Arc::clone(session));
    let (held, taken) = std::sync::mpsc::channel();
    writfold_runtime::threads::spawn(move || {
        let Ok(mut before) = session.lock() else {
            return;
        };
        held.send(()).ok();
        let Ok(tree) = std::fs::canonicalize(tree) else {
            return;
        };
        // With no list, a walk would take every ignored folder's repository.
        let Some(ignored) = crate::tools::ignored::folders(&tree, &kb) else {
            before.unlisted = true;
            return;
        };
        let (found, _) = walked(&tree, &|from| ignored.contains(from), WALK);
        before.paths.extend(kept_for(&tree, found));
    });
    taken.recv().ok();
}

/// How long the look is waited for before that is said.
const QUIET: Duration = Duration::from_secs(1);

/// Wait for the look at the session's start, and say what there is to say
/// of it.
pub fn settled(session: &Session, say: &mut dyn FnMut(&str)) {
    let began = Instant::now();
    while matches!(session.try_lock(), Err(TryLockError::WouldBlock)) {
        if began.elapsed() >= QUIET {
            say("waiting for the look at the repositories in the work tree\n");
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if let Ok(mut before) = session.lock()
        && std::mem::take(&mut before.unlisted)
    {
        say(
            "note: Git did not list what it ignores when the session started, so no repository in the tree was noted then\n",
        );
    }
}

/// Keep the repositories nested in the work tree, for a command that may
/// write there, and watch those that stay writable. `session` is what was
/// kept before and is still there.
pub fn protect(
    more: &mut Folders,
    tree: &Path,
    held: &Inventory,
    session: &Mutex<Kept>,
) -> Watched {
    let (found, cut) = match held.complete {
        true => (listed(tree, held), false),
        false => walked(tree, &|from| held.ignores(from), WALK),
    };
    let mut kept = kept_for(tree, found);
    if let Ok(mut before) = session.lock() {
        let before = &mut before.paths;
        before.retain(|at| std::fs::symlink_metadata(at).is_ok());
        kept.extend(before.iter().filter(|at| at.starts_with(tree)).cloned());
        before.extend(kept.iter().cloned());
    }
    more.keep.extend(kept);
    Watched {
        cut,
        ..Watched::take(tree, held)
    }
}

/// Why a command that would have to keep `kept` places does not run.
pub fn too_many(kept: &[PathBuf]) -> Option<String> {
    (kept.len() > MOST_KEPT).then(|| {
        format!(
            "refused: {} repositories lie in the folders this command may write, more than the {MOST_KEPT} a sandbox keeps read-only; next: let Git ignore the folder that holds them, or ask for `outside`",
            kept.len()
        )
    })
}

/// The files of a Git directory that name what Git runs.
const RUNS: [&str; 3] = ["config", "config.worktree", "commondir"];

/// The most of one such file that is compared.
const MOST: u64 = 256 * 1024;

/// What the repositories under ignored folders run, before a command.
#[derive(Debug, Default)]
pub struct Watched {
    /// The look for repositories stopped before the end of the tree.
    pub cut: bool,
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
            cut: false,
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

/// What `mv` and `ln`, Node and Go print of a folder that is held where it
/// is, in lower case.
const HELD: [&str; 4] = [
    "device or resource busy",
    "cross-device link",
    "resource busy or locked",
    "exdev",
];

/// Under a command's result: why it failed on a repository that is kept or
/// on a folder that holds one, and that not all of the tree was looked at.
pub fn note(failed: bool, tree: &Path, (kept, cut): (&[PathBuf], bool), text: &mut String) {
    if cut {
        text.push_str(&format!(
            "\nnote: this tree has more than {WALK} entries, and a repository beyond them is not kept read-only\n"
        ));
    }
    if !failed {
        return;
    }
    let from = |at: &Path| at.strip_prefix(tree).ok().map(Path::to_owned);
    let mentioned = |text: &str, at: &Path| text.contains(&*at.to_string_lossy());
    let named = (kept.iter().filter_map(|at| from(at))).find(|at| mentioned(text, at));
    if let Some(at) = named {
        let at = at.display();
        text.push_str(&format!(
            "\nnote: {at} is read-only in the sandbox, as the work tree's own .git is, and the folders above it stay in place; next: to commit or re-clone there, do it under a folder Git ignores, or ask for `outside`\n"
        ));
    }
    let said = text.to_lowercase();
    if !HELD.iter().any(|words| said.contains(words)) {
        return;
    }
    let held: Vec<PathBuf> = (pinned(kept, std::slice::from_ref(&tree.to_owned())).iter())
        .filter_map(|at| from(at))
        .collect();
    // The deepest of those named: a short name is part of other paths.
    if let Some(folder) = held.iter().rev().find(|at| mentioned(text, at)) {
        let folder = folder.display();
        text.push_str(&format!(
            "\nnote: {folder} holds a repository and stays in place in the sandbox: it cannot be renamed, and no file is renamed or linked into or out of it; next: copy instead, or ask for `outside`\n"
        ));
    } else if !held.is_empty() {
        // Nothing says one of them is why.
        let held: Vec<String> = held.iter().map(|at| at.display().to_string()).collect();
        text.push_str(&format!(
            "\nnote: if a rename or a link went into or out of {}: a folder that holds a repository stays in place in the sandbox; next: copy instead, or ask for `outside`\n",
            held.join(", ")
        ));
    }
}

#[cfg(test)]
mod tests;
