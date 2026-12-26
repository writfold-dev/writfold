//! The repositories a process may run Git in, outside every sandbox.
//!
//! A repository's configuration names programs: a filter, the file system
//! monitor, a hook. A contained command keeps the Git directory it was given
//! read-only, but it can make one where there was none (`git init`), and Git
//! run outside then starts what that configuration says. So a place a
//! contained command can write is *fenced* before it first can: in it, Git
//! runs only in a Git directory that was there then, known by its identity
//! and not by its path, or in a linked worktree of one. Anything else is no
//! repository. Outside every fenced place nothing changes.
//!
//! A command the operator let out of the sandbox is theirs, so a repository
//! it makes is trusted when it ends ([`outside`]).
mod contained;
mod inert;
mod programs;
mod record;
pub use contained::{child_held_in, sandbox_has_written};
pub(crate) use programs::own_files;
pub(crate) use programs::wants_safe_path;
pub use programs::{configured, names_a_program};

use super::start;
use crate::contain::Spec;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Why the host runs no Git in a repository a contained command could have
/// made.
pub const MADE_SINCE: &str =
    "a contained command of this session made its repository, or could have";

/// A Git directory's identity: its device, inode and birth time. An inode
/// is used again after a removal; the birth time then differs.
type Identity = (u64, u64, u128);

/// A fenced place.
#[derive(Clone, Default, PartialEq, Debug)]
struct Place {
    /// The Git directories the host runs Git in there.
    kept: BTreeSet<Identity>,
    /// Whether contained commands keep a `.git` here read-only, so that one
    /// found here may be trusted.
    protected: bool,
}

#[derive(Default)]
struct Fences {
    places: BTreeMap<PathBuf, Place>,
    /// Where this is kept, so a resumed session does not look again.
    record: Option<PathBuf>,
    /// Git directories seen and not trusted: they never become so.
    seen: BTreeSet<Identity>,
    /// Places of a session that ran before there was a record.
    unrecorded: BTreeSet<PathBuf>,
    /// The places contained commands that run now can write.
    writing: BTreeMap<u64, Vec<PathBuf>>,
    /// The commands outside the sandbox that run now.
    outside: BTreeMap<u64, Began>,
    next: u64,
}

/// What was so when a command outside the sandbox began.
#[derive(Default)]
struct Began {
    /// The places fenced then: only in one of them can anything be new.
    places: BTreeSet<PathBuf>,
    /// Every Git directory in a fenced place.
    there: BTreeSet<Identity>,
    /// The places a contained command could write while it ran.
    touched: Vec<PathBuf>,
}

static FENCES: Mutex<Fences> = Mutex::new(Fences {
    places: BTreeMap::new(),
    record: None,
    seen: BTreeSet::new(),
    unrecorded: BTreeSet::new(),
    writing: BTreeMap::new(),
    outside: BTreeMap::new(),
    next: 0,
});

fn fences() -> MutexGuard<'static, Fences> {
    FENCES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A repository as found from a folder.
struct Found {
    /// None for a folder that is itself a Git directory.
    work_tree: Option<PathBuf>,
    git_dir: PathBuf,
}

/// The nearest folder at or above `dir` that holds `.git` or is itself a
/// Git directory, which is where Git would stop.
fn discover(dir: &Path) -> Option<Found> {
    for level in dir.ancestors() {
        let dot = level.join(".git");
        let named = if dot.is_dir() {
            Some(dot)
        } else if dot.is_file() {
            let text = std::fs::read_to_string(&dot).ok()?;
            Some(level.join(text.strip_prefix("gitdir:")?.trim()))
        } else {
            None
        };
        if let Some(named) = named {
            return Some(Found {
                work_tree: Some(level.to_owned()),
                git_dir: std::fs::canonicalize(named).ok()?,
            });
        }
        let bare = level.join("HEAD").is_file()
            && (level.join("commondir").is_file()
                || (level.join("objects").is_dir() && level.join("refs").is_dir()));
        if bare {
            return Some(Found {
                work_tree: None,
                git_dir: level.to_owned(),
            });
        }
    }
    None
}

fn identity(dir: &Path) -> Option<Identity> {
    let meta = std::fs::metadata(dir).ok()?;
    let born =
        (meta.created().ok()).and_then(|born| born.duration_since(std::time::UNIX_EPOCH).ok());
    Some((
        meta.dev(),
        meta.ino(),
        born.map_or(0, |born| born.as_nanos()),
    ))
}

/// The Git directories a repository consists of.
fn directories(found: Found) -> impl Iterator<Item = Identity> {
    let shared = std::fs::read_to_string(found.git_dir.join("commondir"))
        .ok()
        .map(|named| found.git_dir.join(named.trim()));
    [Some(found.git_dir), shared]
        .into_iter()
        .flatten()
        .filter_map(|dir| identity(&dir))
}

/// The Git directories of the repository found from `place`.
fn present(place: &Path) -> BTreeSet<Identity> {
    discover(place).into_iter().flat_map(directories).collect()
}

impl Fences {
    fn covers(&self, path: &Path) -> bool {
        self.places.keys().any(|place| path.starts_with(place))
    }

    fn kept(&self, dir: &Path) -> bool {
        identity(dir).is_some_and(|one| self.places.values().any(|place| place.kept.contains(&one)))
    }

    /// Whether Git may run in `git_dir` for `work_tree`.
    fn allows(&self, git_dir: &Path, work_tree: Option<&Path>) -> bool {
        if !self.covers(git_dir) && !work_tree.is_some_and(|tree| self.covers(tree)) {
            return true;
        }
        self.kept(git_dir) || self.linked(git_dir, work_tree)
    }

    /// A linked worktree of a kept repository: its directory is inside the
    /// kept one, where no contained command writes, and names this tree.
    fn linked(&self, git_dir: &Path, work_tree: Option<&Path>) -> bool {
        let Some(trees) = git_dir.parent() else {
            return false;
        };
        let shared = trees.parent().filter(|_| trees.ends_with("worktrees"));
        if !shared.is_some_and(|shared| self.kept(shared)) {
            return false;
        }
        let back = std::fs::read_to_string(git_dir.join("gitdir")).ok();
        work_tree.is_none_or(|tree| {
            back.is_some_and(|back| {
                std::fs::canonicalize(back.trim()).ok()
                    == std::fs::canonicalize(tree.join(".git")).ok()
            })
        })
    }

    fn keep(&self) -> io::Result<()> {
        match &self.record {
            Some(record) => record::write(record, &self.places),
            None => Ok(()),
        }
    }

    /// Fence `place`; a place fenced before keeps only what both say, so
    /// nothing is ever trusted later that was not at first.
    fn narrow(&mut self, path: PathBuf, place: Place) {
        match self.places.get_mut(&path) {
            Some(before) => {
                before.kept.retain(|one| place.kept.contains(one));
                before.protected &= place.protected;
            }
            None => drop(self.places.insert(path, place)),
        }
    }

    /// Why Git is not run for a repository under `path`.
    fn why(&self, path: &Path) -> &'static str {
        if self.unrecorded.iter().any(|place| path.starts_with(place)) {
            "this session began before this version and kept no record of its repository"
        } else if (self.places.iter()).any(|(at, place)| !place.protected && path.starts_with(at)) {
            "approved commands may write its Git directory"
        } else {
            MADE_SINCE
        }
    }

    /// Trust what a command outside the sandbox made: a `.git` that is in a
    /// protected place now and was nowhere when it began, where no contained
    /// command could write meanwhile.
    fn adopt(&mut self, began: &Began) {
        let touched = |at: &Path| began.touched.iter().any(|place| at.starts_with(place));
        let mut found = Vec::new();
        for (at, place) in &self.places {
            if !place.protected || !began.places.contains(at) || touched(at) {
                continue;
            }
            let made = discover(at).filter(|found| found.work_tree.is_some());
            let new: Vec<Identity> = (made.into_iter().flat_map(directories))
                .filter(|one| !began.there.contains(one) && !self.seen.contains(one))
                .collect();
            found.push((at.clone(), new));
        }
        for (at, new) in found {
            if let Some(place) = self.places.get_mut(&at) {
                place.kept.extend(new);
            }
        }
    }
}

/// A contained command that can write some places, while it runs.
#[must_use = "it stands for the command while it is held"]
pub struct Writing(u64);

/// Say that a contained command that can write `places` is about to run.
pub fn writing(places: &[PathBuf]) -> Writing {
    let places: Vec<PathBuf> = (places.iter())
        .filter_map(|place| std::fs::canonicalize(place).ok())
        .collect();
    let mut fences = fences();
    for began in fences.outside.values_mut() {
        began.touched.extend(places.iter().cloned());
    }
    let number = fences.next;
    fences.next = number.wrapping_add(1);
    fences.writing.insert(number, places);
    Writing(number)
}

impl Drop for Writing {
    fn drop(&mut self) {
        fences().writing.remove(&self.0);
    }
}

/// A command outside the sandbox, while it runs.
#[must_use = "what the command made is trusted when this is dropped"]
pub struct Outside(u64);

/// Say that a command the operator let out of the sandbox is about to run.
pub fn outside() -> Outside {
    let mut fences = fences();
    let began = Began {
        places: fences.places.keys().cloned().collect(),
        there: fences.places.keys().flat_map(|at| present(at)).collect(),
        touched: fences.writing.values().flatten().cloned().collect(),
    };
    let number = fences.next;
    fences.next = number.wrapping_add(1);
    fences.outside.insert(number, began);
    Outside(number)
}

impl Drop for Outside {
    fn drop(&mut self) {
        let mut fences = fences();
        if let Some(began) = fences.outside.remove(&self.0) {
            fences.adopt(&began);
            // As in `fence`: a record not written is looked at again.
            drop(fences.keep());
        }
    }
}

/// Fence the places of a session and keep them in `record`. `roots` are its
/// tree and its KB. A session that ran `earlier` trusts only what its record
/// says, and nothing without one.
pub fn open(record: Option<&Path>, roots: &[&Path], earlier: bool) -> io::Result<()> {
    let saved = match record {
        Some(record) => record::read(record)?,
        None => None,
    };
    let mut fences = fences();
    for (path, place) in saved.iter().flatten() {
        fences.narrow(path.clone(), place.clone());
    }
    for root in roots {
        let root = std::fs::canonicalize(root)?;
        let mut kept = present(&root);
        match &saved {
            Some(saved) => {
                let then = saved.get(&root);
                kept.retain(|one| then.is_some_and(|then| then.kept.contains(one)));
            }
            // With no record, only a repository whose configuration can
            // start no program, whoever made it.
            None if earlier && !inert::repository(&root) => {
                kept.clear();
                fences.unrecorded.insert(root.clone());
            }
            None if earlier => {}
            None => {}
        }
        let protected = true;
        fences.narrow(root, Place { kept, protected });
    }
    contained::session(record);
    fences.record = record.map(Path::to_owned);
    fences.keep()
}

/// A contained command is about to be able to write `place`. When that is
/// the first such time, a `protected` place keeps the repository that is
/// there now.
pub fn fence(place: &Path, protected: bool) {
    let Ok(place) = std::fs::canonicalize(place) else {
        return;
    };
    let mut fences = fences();
    if fences.places.contains_key(&place) {
        return;
    }
    let kept = if protected {
        present(&place)
    } else {
        BTreeSet::new()
    };
    fences.places.insert(place, Place { kept, protected });
    // A record that could not be written leaves a resumed session to look
    // at this place again; the call that fences it is not refused for that.
    drop(fences.keep());
}

/// The sandbox for `spec`. What it can write is fenced first: the host runs
/// Git there only in a repository that was there before. An approved folder's
/// `.git` is writable, so none found there is trusted.
pub fn sandboxed(spec: &Spec<'_>) -> Command {
    if spec.write {
        let work = spec.more.work.iter().map(PathBuf::as_path);
        for place in std::iter::once(spec.tree).chain(work) {
            fence(place, true);
        }
    }
    for place in spec.more.write.iter().chain(spec.outputs) {
        fence(place, false);
    }
    contained::starting(spec);
    crate::contain::sandbox::command(spec)
}

/// Whether Git may run with `git_dir` and, when it has one, `work_tree`.
pub(super) fn allows(git_dir: &Path, work_tree: Option<&Path>) -> bool {
    let fences = fences();
    if fences.places.is_empty() {
        return true;
    }
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    fences.allows(&real(git_dir), work_tree.map(real).as_deref())
}

/// Whether a session can write `real`, a path without links: it is in a
/// fenced place.
pub(super) fn open_to_session(real: &Path) -> bool {
    fences().covers(real)
}

/// The keys under which the repository found from `dir` names programs in
/// its own configuration; none where Git is not run there.
pub fn named_programs(dir: &Path) -> Vec<String> {
    let listed = start::operator(dir, start::Does::Reads, "config")
        .and_then(|mut git| git.args(["--list", "--show-scope", "-z"]).output());
    match listed {
        Ok(out) if out.status.success() => programs::keys_that_start(&out.stdout),
        _ => Vec::new(),
    }
}

/// Why Git is not run in the repository found from `dir`, when there is one
/// and it is not to be trusted.
pub fn refused(dir: &Path) -> Option<String> {
    let dir = std::fs::canonicalize(dir).ok()?;
    let found = discover(&dir)?;
    if allows(&found.git_dir, found.work_tree.as_deref()) {
        return None;
    }
    let at = (found.work_tree.as_deref().unwrap_or(&found.git_dir)).to_owned();
    let mut fences = fences();
    // Seen and not trusted: a command outside does not make it new.
    if fences.outside.is_empty() {
        fences.seen.extend(directories(found));
    }
    Some(format!(
        "Writfold runs no Git in {0}: {1}; next: to have it used, type /work {0}, or start a new writfold there",
        at.display(),
        fences.why(&at)
    ))
}

/// The operator asks for the repository at `dir` to be used: it is trusted
/// from here on. True when it was not before. Only ever their own act.
pub fn trust(dir: &Path) -> bool {
    let Ok(dir) = std::fs::canonicalize(dir) else {
        return false;
    };
    if refused(&dir).is_none() {
        return false;
    }
    let ids = present(&dir);
    let mut fences = fences();
    fences.seen.retain(|one| !ids.contains(one));
    fences.unrecorded.retain(|place| !dir.starts_with(place));
    let place = fences.places.entry(dir).or_default();
    place.kept.extend(ids);
    place.protected = true;
    drop(fences.keep());
    true
}

/// Whether a command that reads the work tree of `dir`, as a status does,
/// runs no program from it. Only asked in a fenced place: elsewhere nothing
/// a session writes is read.
pub fn reads_safely(dir: &Path) -> bool {
    let real = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_owned());
    if !fences().covers(&real) {
        return true;
    }
    let top = discover(&real).and_then(|found| found.work_tree);
    let listed = start::host_git().ok().and_then(|program| {
        let git = start::Git::Found(&program);
        let at = start::At::Folder(dir);
        let mut ask =
            start::start(git, start::Env::Operator, at, start::Does::Reads, "config").ok()?;
        ask.args(["--list", "--show-origin", "-z"]).output().ok()
    });
    let (Some(top), Some(listed)) = (top, listed.filter(|out| out.status.success())) else {
        return false;
    };
    let fields: Vec<String> = (listed.stdout.split(|byte| *byte == 0))
        .filter(|field| !field.is_empty())
        .map(|field| String::from_utf8_lossy(field).into_owned())
        .collect();
    let search = std::env::var_os("PATH").unwrap_or_default();
    configured(&top, &fields, &search, false).is_ok()
}

/// Point a `git` the host is about to start at `dir`. In a fenced place the
/// repository is named outright, so nothing on the way can choose another;
/// where there is none to trust, the line that says so.
pub(super) fn aim(git: &mut Command, dir: &Path) -> Result<(), String> {
    let real = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_owned());
    if !fences().covers(&real) {
        git.arg("-C").arg(dir);
        return Ok(());
    }
    if let Some(why) = refused(&real) {
        return Err(why);
    }
    let found = discover(&real).ok_or("no Git repository here")?;
    git.arg("--git-dir").arg(&found.git_dir);
    if let Some(tree) = &found.work_tree {
        git.arg("--work-tree").arg(tree);
    }
    git.arg("-C").arg(dir);
    Ok(())
}
