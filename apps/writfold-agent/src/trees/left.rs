//! The trees that stay: said as the program leaves, and, where a session
//! was killed before it could, at the next start.
//!
//! A session holds a lock on a file of its name in `tree-locks/`, beside the
//! folder of the trees. A tree whose lock nobody holds belongs to a session
//! that is over.
use std::collections::BTreeSet;
use std::fs::File;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The most paths one line names.
pub(super) const MOST: usize = 10;

/// A line, and the trees it names.
type Line = (String, Vec<PathBuf>);

/// What a session that ends leaves, for the program to print once the
/// screen is the terminal's again.
static LEFT: Mutex<Vec<Line>> = Mutex::new(Vec::new());

/// The lines of the sessions that ended, once.
pub(crate) fn said_at_exit() -> Vec<Line> {
    std::mem::take(&mut *LEFT.lock().unwrap_or_else(PoisonError::into_inner))
}

pub(super) fn say_at_exit(line: String, trees: Vec<PathBuf>) {
    LEFT.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((line, trees));
}

/// `items`, joined, the first [`MOST`] of them by name.
pub(super) fn capped(items: &[String]) -> String {
    let mut out = items.iter().take(MOST).cloned().collect::<Vec<_>>();
    if items.len() > MOST {
        out.push(format!("and {} more", items.len() - MOST));
    }
    out.join(", ")
}

/// Where the trees are kept, under the repository's private directory: a
/// folder of their own.
pub(super) const UNDER: &str = "writfold/child-trees";
/// Where earlier releases made them, which holds other folders too.
const EARLIER: &str = "writfold/trees";

/// The trees kept under `git_dir`, in either place. In the earlier one only
/// what is a work tree, which has a `.git` file, is a tree. No link is
/// followed.
pub(super) fn found(git_dir: &Path) -> BTreeSet<PathBuf> {
    let is = |path: &Path, dir: bool| {
        std::fs::symlink_metadata(path).is_ok_and(|meta| match dir {
            true => meta.is_dir(),
            false => meta.is_file(),
        })
    };
    let mut found = BTreeSet::new();
    for (under, earlier) in [(UNDER, false), (EARLIER, true)] {
        let entries = std::fs::read_dir(git_dir.join(under));
        let paths = entries.into_iter().flatten().filter_map(Result::ok);
        found.extend(
            paths
                .map(|entry| entry.path())
                .filter(|path| is(path, true) && (!earlier || is(&path.join(".git"), false))),
        );
    }
    found
}

/// The tree of one entry of `git worktree list --porcelain`, where an
/// earlier release made it elsewhere than in `found`: in a `writfold/trees`
/// folder that lies in a Git directory, on no branch, and named for a session
/// and a child. Any other work tree is the person's.
pub(super) fn listed(entry: &str) -> Option<PathBuf> {
    let mut lines = entry.lines();
    let path = PathBuf::from(lines.next()?.strip_prefix("worktree ")?);
    let detached = lines.any(|line| line == "detached");
    let (_, child) = path.file_name()?.to_str()?.rsplit_once('-')?;
    let numbered = !child.is_empty() && child.bytes().all(|byte| byte.is_ascii_digit());
    let under = path
        .parent()
        .filter(|under| under.ends_with("writfold/trees"))?;
    let ours = detached
        && numbered
        && git_directory(under.parent()?.parent()?)
        && std::fs::symlink_metadata(path.join(".git")).is_ok_and(|meta| meta.is_file());
    ours.then_some(path)
}

/// Whether `dir` is a Git directory itself, and no work tree.
fn git_directory(dir: &Path) -> bool {
    dir.join("HEAD").is_file()
        && (dir.join("objects").is_dir() || dir.join("commondir").is_file())
        && std::fs::symlink_metadata(dir.join(".git"))
            .is_err_and(|why| why.kind() == std::io::ErrorKind::NotFound)
}

/// The session a tree is named for, and the folder its tree is in.
pub(super) fn of(tree: &Path) -> Option<(&Path, &str)> {
    let name = tree.file_name()?.to_str()?;
    Some((tree.parent()?, name.rsplit_once('-')?.0))
}

/// The lock of `session` for the trees under `trees`, when nobody else
/// holds it.
pub(super) fn lock(trees: &Path, session: &str) -> Option<File> {
    let locks = trees.with_file_name("tree-locks");
    std::fs::create_dir_all(&locks).ok()?;
    let name = locks.join(session);
    // `writfold trees prune` removes a lock nobody holds: a file that is no
    // longer the one under this name locks nothing, and the name is taken
    // again.
    for _ in 0..TRIES {
        let file = File::options().create(true).append(true).open(&name).ok()?;
        file.try_lock().ok()?;
        let held = file.metadata().ok()?;
        if std::fs::metadata(&name).is_ok_and(|named| named.ino() == held.ino()) {
            return Some(file);
        }
    }
    None
}

/// How often a lock is tried for.
pub(super) const TRIES: u32 = 10;

fn beside(tree: &Path, ending: &str) -> PathBuf {
    let mut name = tree.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// The endings of the files kept beside a tree.
pub(super) const BESIDE: [&str; 2] = [".named", ".base"];

/// Nothing is kept beside `tree`: a new one, or one that is gone.
pub(super) fn unmarked(tree: &Path) {
    for ending in BESIDE {
        std::fs::remove_file(beside(tree, ending)).unwrap_or_default();
    }
}

/// Record what `tree` started from, for a command run when its session is
/// over.
pub(super) fn record(tree: &Path, base: &str, head: &str) {
    // Where it cannot be written, the tree is taken to hold work.
    std::fs::write(beside(tree, ".base"), format!("{base}\n{head}\n")).unwrap_or_default();
}

/// The commit `tree` started from, where that was recorded.
pub(super) fn recorded(tree: &Path) -> Option<String> {
    let text = std::fs::read_to_string(beside(tree, ".base")).ok()?;
    text.lines().next().map(str::to_owned)
}

/// `trees` were said to the operator: they are not said as new again.
pub(crate) fn named(trees: &[PathBuf]) {
    for tree in trees {
        // Where it cannot be written, the tree is named once more.
        std::fs::write(beside(tree, ".named"), "").unwrap_or_default();
    }
}

/// The trees under `git_dir` of sessions that are over: those nothing has
/// named yet, and how many there are in all.
pub(super) fn behind(git_dir: &Path) -> (Vec<PathBuf>, usize) {
    let over = |tree: &PathBuf| of(tree).is_some_and(|(under, id)| lock(under, id).is_some());
    let left: Vec<PathBuf> = found(git_dir).into_iter().filter(over).collect();
    let all = left.len();
    let new = left
        .into_iter()
        .filter(|tree| !beside(tree, ".named").exists())
        .collect();
    (new, all)
}
