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
pub mod derive;
pub mod lock;
pub mod place;
pub mod query;
mod refresh;
pub mod schema;
pub mod search;
pub mod verify;

use crate::error::{KbError, Result};
use crate::layout::classify;
use crate::workspace::{CANCELLED, Repo, Workspace, budgets};
use build::Input;
use place::Place;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;
use writfold_core::publish::{Publish, derived};
use writfold_runtime::git::{GitExecutable, kb_ls_files, kb_ls_ignored, kb_status};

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
    /// The write lock was not free within 500 ms: the answer comes from
    /// the stored index, this many changed paths behind.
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

/// HEAD and the digest of every dirty KB input, from one `status` spawn.
pub fn observe(ws: &Workspace, repo: &Repo, git: &GitExecutable<'_>) -> Result<Snapshot> {
    let status = kb_status(git, repo.reads(), repo.pathspec(), budgets()?, &CANCELLED)?;
    let mut dirty = Vec::new();
    for entry in &status.dirty {
        let Some(path) = entry.path.strip_prefix(repo.prefix.as_str()) else {
            continue;
        };
        if classify(path).is_some() {
            let digest = match std::fs::read(ws.root.join(path)) {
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
    Ok(Snapshot { pin, dirty })
}

/// The bytes the pin digest covers: HEAD, then each dirty input.
pub fn pin_material(head: &str, dirty: &[(String, String)]) -> String {
    let mut material = format!("writfold-kb-pin/1\n{head}\n");
    for (path, digest) in dirty {
        material.push_str(&format!("{path}\0{digest}\n"));
    }
    material
}

/// Open the index for the current snapshot: as is, refreshed, or rebuilt
/// (always rebuilt when `force` is set).
pub fn open(ws: &Workspace, git: Option<&GitExecutable<'_>>, force: bool) -> Result<Opened> {
    open_probed(ws, git, force, &|_| {})
}

/// [`open`]; `probe` is called with `opened` once the stored index is
/// open and before it is refreshed (tests put a rebuild in place there).
pub fn open_probed(
    ws: &Workspace,
    git: Option<&GitExecutable<'_>>,
    force: bool,
    probe: &dyn Fn(&str),
) -> Result<Opened> {
    let (Some(repo), Some(git)) = (&ws.repo, git) else {
        let mut conn = Connection::open_in_memory()?;
        build::build(&mut conn, inputs(&ws.root, walk(&ws.root)?), &[])?;
        return Ok(Opened {
            conn,
            pin: unpinned(),
            state: IndexState::Rebuilt,
            file: None,
        });
    };
    let place = Place::of(repo)?;
    for _ in 0..ATTEMPTS {
        if let Some(opened) = attempt(ws, repo, git, (&place, probe), force)? {
            return Ok(opened);
        }
    }
    Err(KbError::Refused(
        "the KB kept changing while the index was refreshed; try again".into(),
    ))
}

/// Observations before an invocation gives up on a moving KB.
const ATTEMPTS: usize = 3;

/// How long a command waits for another process that is building the
/// index before it says who that is. `WRITFOLD_KB_BUILD_WAIT_MS` sets
/// another bound.
pub const BUILD_WAIT: Duration = Duration::from_secs(60);

fn build_wait() -> Duration {
    std::env::var("WRITFOLD_KB_BUILD_WAIT_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map_or(BUILD_WAIT, Duration::from_millis)
}

/// The build lock of `place` for `what`, or the refusal that names who
/// holds it. `None`: this file system has no locks, and the build goes on
/// without one, sweeping nothing.
pub(crate) fn building(place: &Place, what: &str) -> Result<Option<lock::Held>> {
    let wait = build_wait();
    match lock::acquire(&place.build_lock(), what, wait)? {
        lock::Wait::Held(held) if held.sure => Ok(Some(held)),
        lock::Wait::Held(_) => Ok(None),
        lock::Wait::Busy(holder) => Err(KbError::Refused(format!(
            "another process is building the index: {holder}, and {} s of waiting did not see \
             the end. Run the command again; it uses the index once that one is done",
            wait.as_secs()
        ))),
        lock::Wait::ReadOnly => Err(KbError::Refused(format!(
            "there is no index to answer from and {} cannot be written, so none can be built \
             here; run the command once where it can",
            place.dir().display()
        ))),
    }
}

/// What the stored index gave an attempt.
enum Stored {
    Use(Opened),
    /// The KB moved while the index was refreshed.
    Moved,
    /// There is none this build can read and refresh.
    Build,
}

/// The index the pointer names, refreshed to `snapshot` when it is behind.
fn stored(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    (place, held, probe): (&Place, Option<&lock::Held>, &dyn Fn(&str)),
    snapshot: &Snapshot,
) -> Result<Stored> {
    for _ in 0..place::RESOLVES {
        let Some(file) = place.current() else {
            return Ok(Stored::Build);
        };
        let mut conn = match existing(&file)? {
            Existing::Ready(conn) => conn,
            Existing::Unusable => return Ok(Stored::Build),
            // A rebuild replaced the pointer and unlinked the file between
            // the read of the pointer and the open.
            Existing::Gone => continue,
        };
        probe("opened");
        let opened = |conn, pin, state| Opened {
            conn,
            pin,
            state,
            file: Some(file.clone()),
        };
        let outcome = match refresh::refresh(&mut conn, ws, repo, git, snapshot) {
            Ok(outcome) => outcome,
            // The file was replaced after it was opened: SQLite refuses a
            // write to a file that left its path. Nothing was written.
            Err(KbError::Sqlite(error)) if busy::moved(&error) => continue,
            Err(error) => return Err(error),
        };
        // A write waited briefly; the answer's reads wait as readers do.
        conn.busy_timeout(busy::READ_WAIT)?;
        return Ok(match outcome {
            refresh::Outcome::Current => {
                Stored::Use(opened(conn, snapshot.pin.clone(), IndexState::Fresh))
            }
            refresh::Outcome::Done(n) => {
                if std::env::var_os("WRITFOLD_KB_VERIFY").is_some_and(|v| v == "1") {
                    shadow(ws, repo, git, (&file, held), snapshot)?;
                }
                Stored::Use(opened(conn, snapshot.pin.clone(), IndexState::Refreshed(n)))
            }
            refresh::Outcome::Behind(pin, n) => {
                Stored::Use(opened(conn, pin, IndexState::Behind(n)))
            }
            refresh::Outcome::Moved => Stored::Moved,
            refresh::Outcome::Rebuild => Stored::Build,
        });
    }
    Ok(Stored::Build)
}

/// One observe-derive-recheck round; `None` when the KB moved meanwhile.
fn attempt(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    (place, probe): (&Place, &dyn Fn(&str)),
    force: bool,
) -> Result<Option<Opened>> {
    let mut snapshot = observe(ws, repo, git)?;
    if !force {
        match stored(ws, repo, git, (place, None, probe), &snapshot)? {
            Stored::Use(opened) => return Ok(Some(opened)),
            Stored::Moved => return Ok(None),
            Stored::Build => {}
        }
    }
    // One process builds; the others wait and use what it built.
    let held = building(place, if force { "rebuild" } else { "build" })?;
    if let Some(held) = &held {
        // Whoever held the lock before may have built what this one needs.
        if held.waited {
            snapshot = observe(ws, repo, git)?;
        }
        if !force {
            match stored(ws, repo, git, (place, Some(held), probe), &snapshot)? {
                Stored::Use(opened) => return Ok(Some(opened)),
                Stored::Moved => return Ok(None),
                Stored::Build => {}
            }
        }
        place.sweep();
    }
    let temporary = place.temporary("rebuild");
    build_file(&temporary, inputs(&ws.root, listed(repo, git)?), &snapshot)?;
    let moved = observe(ws, repo, git)?.pin.digest != snapshot.pin.digest;
    if !matches!(derived(moved), Publish::Replace) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort cleanup of an unused file"
        )]
        let _ = std::fs::remove_file(&temporary);
        return Ok(None);
    }
    let file = place.put(&temporary, place::SWAP_WAIT)?;
    drop(held);
    Ok(Some(Opened {
        conn: connect(&file)?,
        pin: snapshot.pin,
        state: IndexState::Rebuilt,
        file: Some(file),
    }))
}

/// A hook's read of the index: `None` when there is none it can read
/// within [`busy::BRIEF_WAIT`], and the hook then says less.
pub fn peek(repo: &Repo) -> Option<Connection> {
    let place = Place::of(repo).ok()?;
    for _ in 0..place::RESOLVES {
        let file = place.current()?;
        if let Some(conn) = busy::peek(&file) {
            return Some(conn);
        }
        if file.exists() {
            return None;
        }
    }
    None
}

/// `WRITFOLD_KB_VERIFY=1`: compare every refresh with a rebuild; on a
/// mismatch the rebuild replaces the index and the call fails.
fn shadow(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    (file, held): (&Path, Option<&lock::Held>),
    snapshot: &Snapshot,
) -> Result<()> {
    let report = verify::against_rebuild(ws, repo, git, (file, held), snapshot, (&|| {}, &|| {}))?;
    match (report.replaced, report.first_difference()) {
        (true, Some(difference)) => Err(KbError::Mismatch(format!(
            "refresh differs from a rebuild at {difference}; the index was rebuilt"
        ))),
        _ => Ok(()),
    }
}

/// A read-write connection that waits up to [`busy::READ_WAIT`] for another
/// process's write. A write on it waits [`busy::BRIEF_WAIT`].
pub fn connect(file: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    conn.busy_timeout(busy::READ_WAIT)?;
    Ok(conn)
}

enum Existing {
    Ready(Connection),
    /// No file at this name.
    Gone,
    /// Not an index this build can read.
    Unusable,
}

/// The index at `file` when it was built by this schema and extractor. A
/// busy one is an error, never a reason to rebuild ([`busy`]).
fn existing(file: &Path) -> Result<Existing> {
    let conn = match connect(file) {
        Ok(conn) => conn,
        Err(_) if !file.exists() => return Ok(Existing::Gone),
        Err(error) => return Err(error),
    };
    let read = |key: &str| -> rusqlite::Result<Option<String>> {
        conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
    };
    let matches = || -> rusqlite::Result<bool> {
        Ok(read("schema")?.as_deref() == Some(schema::SCHEMA)
            && read("extractor")?.as_deref() == Some(schema::EXTRACTOR)
            && read("dirty_set")?.is_some())
    };
    match matches() {
        Ok(true) => Ok(Existing::Ready(conn)),
        Ok(false) => Ok(Existing::Unusable),
        Err(error) if busy::unusable(&error) => Ok(Existing::Unusable),
        Err(error) => Err(error.into()),
    }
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
    // A file that cannot be removed must not be built into: the build
    // would mix with whatever it already holds.
    match std::fs::remove_file(target) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
        Ok(()) | Err(_) => {}
    }
    let mut conn = Connection::open(target)?;
    conn.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;")?;
    build::build(&mut conn, inputs, &snapshot_meta(snapshot))?;
    conn.execute_batch("PRAGMA journal_mode = DELETE;")?;
    Ok(())
}

/// One input read from the work tree; `None` when the file is gone.
pub fn input(root: &Path, path: String) -> Option<Input> {
    let kind = classify(&path)?;
    if path.contains('\u{fffd}') {
        let bytes = Err("path is not UTF-8".to_owned());
        return Some(Input { path, kind, bytes });
    }
    let file = root.join(&path);
    let bytes = match std::fs::read(&file) {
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
