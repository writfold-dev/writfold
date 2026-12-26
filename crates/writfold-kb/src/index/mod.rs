//! The derived SQLite index. The observed snapshot is HEAD plus the digest
//! of every dirty or untracked KB input under the root, from one
//! `git status` spawn and a hash of those files only. A stored index at the
//! same snapshot is used as is; one at another snapshot is refreshed in
//! place (the changed files' Phase A rows replaced, Phase B recomputed); a
//! missing index or an unknown stored head is rebuilt in full, into a file
//! of its own that a pointer then names ([`place`]), by one process at a
//! time ([`lock`]).
pub mod build;
pub mod busy;
pub mod compare;
pub mod derive;
pub mod forms;
pub mod grams;
mod held;
pub mod lens;
pub mod lock;
pub mod mentions;
mod open;
mod partial;
pub mod place;
pub mod query;
mod refresh;
pub mod refs;
mod rounds;
pub mod schema;
pub mod search;
pub mod sibling;
mod sound;
mod space;
mod stat;
pub mod sweep;
pub mod takeover;
pub mod verify;
pub mod wait;

use crate::error::Result;
use crate::layout::classify;
use crate::workspace::{CANCELLED, Repo, Workspace, budgets};
use build::Input;
pub use open::{BUILD_WAIT, connect, current, open, open_probed, peek, replace_damaged, sound};
pub(crate) use open::{Building, building};
pub use refresh::hold_at_most;
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use writfold_runtime::git::stale::kb_index_stale;
use writfold_runtime::git::{GitExecutable, KbStatus, kb_ls_files, kb_ls_ignored};

/// The observed snapshot: HEAD (if any), the number of dirty KB inputs, and
/// a digest binding both (the index pin and the cursor binding).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pin {
    pub head: Option<String>,
    pub dirty: usize,
    pub digest: String,
}

impl Pin {
    /// `<commit12>[+dirty:<n>]`, or `none` outside Git or before a commit.
    pub fn label(&self) -> String {
        match &self.head {
            None => "none".into(),
            Some(head) if self.dirty == 0 => head.chars().take(12).collect(),
            Some(head) => format!("{}+dirty:{}", &head[..head.len().min(12)], self.dirty),
        }
    }
}

/// A pin and the dirty KB inputs it covers, as `(path, content digest)`
/// sorted by path.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub pin: Pin,
    pub dirty: Vec<(String, String)>,
}

/// How this invocation came by its index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IndexState {
    Fresh,
    /// Refreshed in place; the number of files re-derived.
    Refreshed(usize),
    Rebuilt,
    /// The answer comes from the stored index, this many changed paths
    /// behind: its write lock was not free within 500 ms, or the KB
    /// changed again during each try to refresh it (#1238).
    Behind(usize),
    /// Built in memory from a commit's files for one `--at` answer
    /// ([`crate::at`]); the index file is not opened.
    At,
}

impl IndexState {
    pub fn label(self) -> String {
        match self {
            Self::Fresh => "fresh".into(),
            Self::Refreshed(n) => format!("refreshed:{n}"),
            Self::Rebuilt => "rebuilt".into(),
            Self::Behind(n) => format!("behind:{n}"),
            Self::At => "at".into(),
        }
    }
}

pub struct Opened {
    pub conn: Connection,
    pub pin: Pin,
    pub state: IndexState,
    /// The index file; `None` when the KB is not under Git (in memory).
    pub file: Option<PathBuf>,
    /// The work tree whose index this opening took over
    /// ([`takeover`]); `None` otherwise.
    pub taken: Option<PathBuf>,
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The pin of a KB outside Git: always rebuilt in memory.
fn unpinned() -> Pin {
    Pin {
        head: None,
        dirty: 0,
        digest: hex(&Sha256::digest(b"writfold-kb-pin/1\nnone")),
    }
}

/// HEAD and the digest of every dirty KB input, from one `status` spawn,
/// asked now: what a recheck observes.
pub fn observe(ws: &Workspace, repo: &Repo, git: &GitExecutable<'_>) -> Result<Snapshot> {
    let status = ws.look.tree_state_now(git, repo.reads(), repo.pathspec())?;
    Ok(pin_from_status(ws, repo, status))
}

/// The observation a command starts from: the one it has already made, when
/// it only reads ([`crate::look`]), else [`observe`].
pub(crate) fn first_look(ws: &Workspace, repo: &Repo, git: &GitExecutable<'_>) -> Result<Snapshot> {
    if let Some(seen) = ws.look.pin_held(repo.reads(), repo.pathspec()) {
        return Ok(seen);
    }
    let status = ws.look.tree_state(git, repo.reads(), repo.pathspec())?;
    Ok(pin_from_status(ws, repo, status))
}

fn pin_from_status(ws: &Workspace, repo: &Repo, status: KbStatus) -> Snapshot {
    let mut dirty = Vec::new();
    for entry in &status.dirty {
        let Some(path) = entry.path.strip_prefix(repo.prefix.as_str()) else {
            continue;
        };
        if classify(path).is_some() {
            let digest = match bytes_of(&ws.root.join(path)) {
                Ok(bytes) => hex(&Sha256::digest(&bytes)),
                Err(_) => "absent".into(),
            };
            dirty.push((path.to_owned(), digest));
        }
    }
    dirty.sort();
    dirty.dedup();
    let head = status.head.map(|id| id.as_str().to_owned());
    let material = pin_material(head.as_deref().unwrap_or("none"), &dirty);
    let pin = Pin {
        head,
        dirty: dirty.len(),
        digest: hex(&Sha256::digest(material.as_bytes())),
    };
    let snapshot = Snapshot { pin, dirty };
    rounds::looked(&snapshot.pin.digest);
    ws.look.hold_pin(repo.reads(), repo.pathspec(), &snapshot);
    snapshot
}

/// The bytes the pin digest covers: HEAD, then each dirty input.
pub fn pin_material(head: &str, dirty: &[(String, String)]) -> String {
    let mut material = format!("writfold-kb-pin/1\n{head}\n");
    for (path, digest) in dirty {
        material.push_str(&format!("{path}\0{digest}\n"));
    }
    material
}

/// The `meta` rows that record the snapshot an index was derived at.
pub fn snapshot_meta(snapshot: &Snapshot) -> [(&'static str, String); 4] {
    let dirty_set: String = snapshot
        .dirty
        .iter()
        .map(|(path, digest)| format!("{path}\0{digest}\n"))
        .collect();
    [
        ("pin", snapshot.pin.digest.clone()),
        (
            "head",
            snapshot.pin.head.clone().unwrap_or_else(|| "none".into()),
        ),
        ("dirty", snapshot.pin.dirty.to_string()),
        ("dirty_set", dirty_set),
    ]
}

/// Whether Git's stored data is stale for the KB's files as a whole.
pub fn stat_data_stale(repo: &Repo, git: &GitExecutable<'_>) -> Result<bool> {
    let pathspec = repo.pathspec();
    let limits = budgets()?;
    Ok(kb_index_stale(
        git,
        repo.reads(),
        pathspec,
        limits,
        &CANCELLED,
    )?)
}

/// Every KB input path Git lists (tracked, or untracked and not ignored),
/// relative to the root.
pub fn listed(repo: &Repo, git: &GitExecutable<'_>) -> Result<Vec<String>> {
    let listed = kb_ls_files(git, repo.reads(), repo.pathspec(), budgets()?, &CANCELLED)?;
    Ok(listed
        .iter()
        .filter_map(|p| p.strip_prefix(repo.prefix.as_str()))
        .filter(|p| classify(p).is_some())
        .map(str::to_owned)
        .collect())
}

/// Every path Git lists under the KB (tracked, or untracked and not
/// ignored), relative to the root, whatever its kind (#217).
pub fn listed_all(repo: &Repo, git: &GitExecutable<'_>) -> Result<Vec<String>> {
    let listed = kb_ls_files(git, repo.reads(), repo.pathspec(), budgets()?, &CANCELLED)?;
    Ok(listed
        .iter()
        .filter_map(|p| p.strip_prefix(repo.prefix.as_str()))
        .map(str::to_owned)
        .collect())
}

/// The KB input paths Git ignores (#218): out of the index's universe by
/// the KB's own committed ignore rules, so declared out, never remainder.
pub fn ignored(repo: &Repo, git: &GitExecutable<'_>) -> Result<Vec<String>> {
    let ignored = kb_ls_ignored(git, repo.reads(), repo.pathspec(), budgets()?, &CANCELLED)?;
    Ok(ignored
        .iter()
        .filter_map(|p| p.strip_prefix(repo.prefix.as_str()))
        .filter(|p| classify(p).is_some())
        .map(str::to_owned)
        .collect())
}

/// Build `inputs` into the file `target` (replaced if present), reading
/// them one at a time.
pub fn build_file(
    target: &Path,
    inputs: impl IntoIterator<Item = Input>,
    snapshot: &Snapshot,
) -> Result<()> {
    let dir = target.parent().unwrap_or(Path::new("."));
    space::sort_beside(dir);
    space::named(build_into(target, inputs, snapshot), dir)
}

fn build_into(
    target: &Path,
    inputs: impl IntoIterator<Item = Input>,
    snapshot: &Snapshot,
) -> Result<()> {
    // A file that cannot be removed must not be built into: the build
    // would mix with whatever it already holds.
    match std::fs::remove_file(target) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
        Ok(()) | Err(_) => {}
    }
    let mut conn = Connection::open(target)?;
    conn.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;")?;
    let mut meta = snapshot_meta(snapshot).to_vec();
    meta.push((schema::TRI_EQUAL, snapshot.pin.label()));
    meta.push((schema::TRI_SINCE, "0".into()));
    meta.push((schema::TRI_AT, snapshot.pin.digest.clone()));
    build::build(&mut conn, inputs, &meta, true)?;
    conn.execute_batch("PRAGMA journal_mode = DELETE;")?;
    Ok(())
}

/// The bytes of a record's file, all of them; what is no regular file is
/// refused, not waited for.
fn bytes_of(file: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut opened = writfold_runtime::fs::open_regular_file(file)?;
    std::io::Read::read_to_end(&mut opened, &mut bytes)?;
    Ok(bytes)
}

/// One input read from the work tree; `None` when the file is gone.
pub fn input(root: &Path, path: String) -> Option<Input> {
    let kind = classify(&path)?;
    if path.contains('\u{fffd}') {
        let bytes = Err("path is not UTF-8".to_owned());
        return Some(Input { path, kind, bytes });
    }
    let file = root.join(&path);
    let bytes = match bytes_of(&file) {
        Ok(bytes) => Ok(bytes),
        // A link that is there but leads nowhere is a file nobody can
        // read, not a file that is gone (#220): it is counted unreadable.
        Err(_) if std::fs::read_link(&file).is_ok() && !file.exists() => {
            Err("cannot read: a symbolic link to nothing".to_owned())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => Err(format!("cannot read: {error}")),
    };
    Some(Input { path, kind, bytes })
}

/// Every classified path under `root` as build inputs, in path order, each
/// read only when the build reaches it: no file body is held beyond the
/// one being derived (#58).
pub fn inputs(root: &Path, mut paths: Vec<String>) -> impl Iterator<Item = Input> + '_ {
    paths.sort();
    paths.dedup();
    paths.into_iter().filter_map(move |p| input(root, p))
}

/// Every regular file under `root` (outside Git), skipping dot names.
pub fn walk(root: &Path) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let mut pending = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = pending.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push((entry.path(), format!("{prefix}{name}/")));
            } else if kind.is_file() {
                found.push(format!("{prefix}{name}"));
            }
        }
    }
    Ok(found)
}
