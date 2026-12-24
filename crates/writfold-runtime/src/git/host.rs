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
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Why the host runs no Git in a repository a contained command could have
/// made.
pub const MADE_SINCE: &str = "its Git directory was not there before a command could write there";

/// A Git directory's identity: its device and inode.
type Identity = (u64, u64);

struct Fences {
    /// Each fenced place with the Git directories that were there.
    places: BTreeMap<PathBuf, BTreeSet<Identity>>,
    /// Where this is kept, so a resumed session does not look again.
    record: Option<PathBuf>,
}

static FENCES: Mutex<Fences> = Mutex::new(Fences {
    places: BTreeMap::new(),
    record: None,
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
    std::fs::metadata(dir)
        .ok()
        .map(|meta| (meta.dev(), meta.ino()))
}

/// The Git directories a repository found from `place` consists of.
fn present(place: &Path) -> BTreeSet<Identity> {
    let Some(found) = discover(place) else {
        return BTreeSet::new();
    };
    let shared = std::fs::read_to_string(found.git_dir.join("commondir"))
        .ok()
        .map(|named| found.git_dir.join(named.trim()));
    [Some(found.git_dir), shared]
        .into_iter()
        .flatten()
        .filter_map(|dir| identity(&dir))
        .collect()
}

impl Fences {
    fn covers(&self, path: &Path) -> bool {
        self.places.keys().any(|place| path.starts_with(place))
    }

    fn kept(&self, dir: &Path) -> bool {
        identity(dir).is_some_and(|one| self.places.values().any(|kept| kept.contains(&one)))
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

    /// One line a place: its path and each identity, NUL between.
    fn written(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for (place, kept) in &self.places {
            out.extend_from_slice(place.as_os_str().as_bytes());
            for (device, inode) in kept {
                out.extend_from_slice(format!("\0{device}:{inode}").as_bytes());
            }
            out.extend_from_slice(b"\0\n\0");
        }
        out
    }

    fn keep(&self) -> io::Result<()> {
        let Some(record) = &self.record else {
            return Ok(());
        };
        if let Some(folder) = record.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let next = record.with_extension("next");
        std::fs::write(&next, self.written())?;
        std::fs::rename(next, record)
    }

    /// Fence `place` with `kept`; a place fenced before keeps only what
    /// both say, so nothing is ever trusted later that was not at first.
    fn narrow(&mut self, place: PathBuf, kept: BTreeSet<Identity>) {
        match self.places.get_mut(&place) {
            Some(before) => before.retain(|one| kept.contains(one)),
            None => drop(self.places.insert(place, kept)),
        }
    }
}

fn read(record: &Path) -> io::Result<Option<BTreeMap<PathBuf, BTreeSet<Identity>>>> {
    let bytes = match std::fs::read(record) {
        Ok(bytes) => bytes,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(why),
    };
    let mut places = BTreeMap::new();
    let mut fields = bytes.split(|byte| *byte == 0);
    while let Some(path) = fields.next().filter(|path| !path.is_empty()) {
        let kept = fields
            .by_ref()
            .take_while(|field| *field != b"\n")
            .filter_map(|field| {
                let (device, inode) = std::str::from_utf8(field).ok()?.split_once(':')?;
                Some((device.parse().ok()?, inode.parse().ok()?))
            })
            .collect();
        let path = PathBuf::from(OsString::from_vec(path.to_vec()));
        places.insert(path, kept);
    }
    Ok(Some(places))
}

/// Fence the places of a session and keep them in `record`. `roots` are its
/// tree and its KB. A session that ran `earlier` trusts only what its record
/// says, and nothing without one.
pub fn open(record: Option<&Path>, roots: &[&Path], earlier: bool) -> io::Result<()> {
    let saved = match record {
        Some(record) => read(record)?,
        None => None,
    };
    let mut fences = fences();
    for (place, kept) in saved.iter().flatten() {
        fences.narrow(place.clone(), kept.clone());
    }
    for root in roots {
        let root = std::fs::canonicalize(root)?;
        let mut kept = present(&root);
        match &saved {
            Some(saved) => {
                let then = saved.get(&root);
                kept.retain(|one| then.is_some_and(|then| then.contains(one)));
            }
            None if earlier => kept.clear(),
            None => {}
        }
        fences.narrow(root, kept);
    }
    fences.record = record.map(Path::to_owned);
    fences.keep()
}

/// A contained command is about to be able to write `place`. When that is
/// the first such time, `trust` keeps the repository that is there now.
pub fn fence(place: &Path, trust: bool) {
    let Ok(place) = std::fs::canonicalize(place) else {
        return;
    };
    let mut fences = fences();
    if fences.places.contains_key(&place) {
        return;
    }
    let kept = if trust {
        present(&place)
    } else {
        BTreeSet::new()
    };
    fences.places.insert(place, kept);
    // A record that could not be written leaves a resumed session to look
    // at this place again; the call that fences it is not refused for that.
    drop(fences.keep());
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

/// Why Git is not run in the repository found from `dir`, when there is one
/// and it is not to be trusted.
pub fn refused(dir: &Path) -> Option<String> {
    let dir = std::fs::canonicalize(dir).ok()?;
    let found = discover(&dir)?;
    let trusted = allows(&found.git_dir, found.work_tree.as_deref());
    let at = found.work_tree.unwrap_or(found.git_dir);
    (!trusted).then(|| {
        format!(
            "no Git repository for Writfold in {}: {MADE_SINCE}; next: if you made it, start a new writfold there",
            at.display()
        )
    })
}

/// `git` in `dir`, for the host; [`aim`]ed.
pub fn command(dir: &Path) -> Result<Command, String> {
    let mut git = Command::new("git");
    aim(&mut git, dir)?;
    Ok(git)
}

/// Point a `git` the host is about to start at `dir`. In a fenced place the
/// repository is named outright, so nothing on the way can choose another;
/// where there is none to trust, the line that says so.
pub fn aim(git: &mut Command, dir: &Path) -> Result<(), String> {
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
    // A submodule's `.git` is a file in the tree: never run Git inside one.
    git.args(["-c", "diff.ignoreSubmodules=dirty"]);
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR"] {
        git.env_remove(name);
    }
    Ok(())
}
