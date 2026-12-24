//! The derived SQLite index. The observed snapshot is HEAD plus the digest
//! of every dirty or untracked KB input under the root, from one
//! `git status` spawn and a hash of those files only. A stored index at the
//! same snapshot is used as is; one at another snapshot is refreshed in
//! place (the changed files' Phase A rows replaced, Phase B recomputed); a
//! missing index, another schema or extractor, or an unknown stored head is
//! rebuilt in full.
pub mod build;
pub mod busy;
pub mod derive;
pub mod query;
mod refresh;
pub mod schema;
pub mod search;
pub mod verify;

use crate::error::{KbError, Result};
use crate::layout::classify;
use crate::workspace::{CANCELLED, Repo, Workspace, budgets};
use build::Input;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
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

/// The index file of a KB root inside its repository's Git directory.
pub fn index_file(repo: &Repo) -> Result<PathBuf> {
    let directory = repo.git_dir.join("writfold");
    std::fs::create_dir_all(&directory)?;
    let name = hex(&Sha256::digest(repo.prefix.as_bytes()));
    Ok(directory.join(format!("kb-index-{}.sqlite", &name[..12])))
}

/// Open the index for the current snapshot: as is, refreshed, or rebuilt
/// (always rebuilt when `force` is set).
pub fn open(ws: &Workspace, git: Option<&GitExecutable<'_>>, force: bool) -> Result<Opened> {
    let (Some(repo), Some(git)) = (&ws.repo, git) else {
        let mut conn = Connection::open_in_memory()?;
        build::build(&mut conn, inputs(&ws.root, walk(&ws.root)?), &[], true)?;
        return Ok(Opened {
            conn,
            pin: unpinned(),
            state: IndexState::Rebuilt,
            file: None,
        });
    };
    let file = index_file(repo)?;
    for _ in 0..ATTEMPTS {
        if let Some(opened) = attempt(ws, repo, git, &file, force)? {
            return Ok(opened);
        }
    }
    Err(KbError::Refused(
        "the KB kept changing while the index was refreshed; try again".into(),
    ))
}

/// Observations before an invocation gives up on a moving KB.
const ATTEMPTS: usize = 3;

/// One observe-derive-recheck round; `None` when the KB moved meanwhile.
fn attempt(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    file: &Path,
    force: bool,
) -> Result<Option<Opened>> {
    let snapshot = observe(ws, repo, git)?;
    if !force && let Some(mut conn) = existing(file)? {
        let opened = |conn, pin, state| Opened {
            conn,
            pin,
            state,
            file: Some(file.to_path_buf()),
        };
        let outcome = refresh::refresh(&mut conn, ws, repo, git, &snapshot)?;
        // A write waited briefly; the answer's reads wait as readers do.
        conn.busy_timeout(busy::READ_WAIT)?;
        match outcome {
            refresh::Outcome::Current => {
                return Ok(Some(opened(conn, snapshot.pin, IndexState::Fresh)));
            }
            refresh::Outcome::Done(n) => {
                if std::env::var_os("WRITFOLD_KB_VERIFY").is_some_and(|v| v == "1") {
                    shadow(ws, repo, git, file, &snapshot)?;
                }
                return Ok(Some(opened(conn, snapshot.pin, IndexState::Refreshed(n))));
            }
            refresh::Outcome::Behind(pin, n) => {
                return Ok(Some(opened(conn, pin, IndexState::Behind(n))));
            }
            refresh::Outcome::Moved => return Ok(None),
            refresh::Outcome::Rebuild => {}
        }
    }
    let temporary = temporary(file, "rebuild");
    sweep(file);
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
    replace(file, &temporary)?;
    Ok(Some(Opened {
        conn: connect(file)?,
        pin: snapshot.pin,
        state: IndexState::Rebuilt,
        file: Some(file.to_path_buf()),
    }))
}

/// `WRITFOLD_KB_VERIFY=1`: compare every refresh with a rebuild; on a
/// mismatch the rebuild replaces the index and the call fails.
fn shadow(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    file: &Path,
    snapshot: &Snapshot,
) -> Result<()> {
    let report = verify::against_rebuild(ws, repo, git, file, snapshot, (&|| {}, &|| {}))?;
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

/// The stored index when it was built by this schema and extractor. A busy
/// one is an error, never a reason to rebuild ([`busy`]).
fn existing(file: &Path) -> Result<Option<Connection>> {
    if !file.exists() {
        return Ok(None);
    }
    let conn = connect(file)?;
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
        Ok(true) => Ok(Some(conn)),
        Ok(false) => Ok(None),
        Err(error) if busy::unusable(&error) => Ok(None),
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

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A temporary index file beside `file` that no other rebuild or verify
/// uses: `.kb-<what>-<pid>-<n>.tmp`, `n` counting this process's calls.
/// The process id alone is not enough (#281): two threads of one process
/// opening a session at once built into, removed and renamed one file,
/// and the second rename found nothing to move.
pub fn temporary(file: &Path, what: &str) -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    file.with_file_name(format!(".kb-{what}-{}-{n}.tmp", std::process::id()))
}

/// The process id in the rest of a temporary index file's name: `<pid>`
/// (as named before #281) or `<pid>-<n>`, each all digits.
fn owner(rest: &str) -> Option<&str> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let pid = match rest.split_once('-') {
        Some((pid, n)) if digits(n) => pid,
        Some(_) => return None,
        None => rest,
    };
    digits(pid).then_some(pid)
}

/// Remove the temporary index files a killed rebuild or verify left
/// beside `file` (`.kb-rebuild-<pid>-<n>.tmp`, `.kb-verify-<pid>-<n>.tmp`,
/// `.kb-shape-<pid>-<n>.tmp`, `.kb-copy-<pid>-<n>.tmp`,
/// `.kb-check-<pid>-<n>.tmp`) whose process is
/// gone. Best effort: a file that cannot be removed is
/// left.
pub fn sweep(file: &Path) {
    let Some(dir) = file.parent() else {
        return;
    };
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let pid = (name
            .strip_prefix(".kb-rebuild-")
            .or_else(|| name.strip_prefix(".kb-verify-"))
            .or_else(|| name.strip_prefix(".kb-shape-"))
            .or_else(|| name.strip_prefix(".kb-copy-"))
            .or_else(|| name.strip_prefix(".kb-check-")))
        .and_then(|rest| rest.strip_suffix(".tmp"))
        .and_then(owner);
        let Some(pid) = pid else {
            continue;
        };
        if pid != std::process::id().to_string() && !Path::new("/proc").join(pid).exists() {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "best-effort cleanup of a dead process's file"
            )]
            let _ = std::fs::remove_file(entry.path());
        }
    }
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
    let mut meta = snapshot_meta(snapshot).to_vec();
    meta.push((schema::TRI_EQUAL, snapshot.pin.label()));
    meta.push((schema::TRI_SINCE, "0".into()));
    build::build(&mut conn, inputs, &meta, true)?;
    conn.execute_batch("PRAGMA journal_mode = DELETE;")?;
    Ok(())
}

/// How long a finished rebuild waits for a writer of the live index before
/// it gives up its place. The wait holds no lock, so nobody waits behind it.
pub const SWAP_WAIT: Duration = Duration::from_secs(30);

/// Move a freshly built index at `temporary` over `file`, carrying over
/// cached verdicts of citations whose token text is unchanged.
pub fn replace(file: &Path, temporary: &Path) -> Result<()> {
    replace_within(file, temporary, SWAP_WAIT)
}

/// The write lock of the index at `file`, held on a connection of its own,
/// or `None` when no index is there. Taking it reads the file, which
/// rolls a dead writer's journal back into the file it belongs to; while
/// it is held no other process has a rollback journal at this path.
fn hold(file: &Path, wait: Duration) -> Result<Option<Connection>> {
    if !file.exists() {
        return Ok(None);
    }
    // A file that does not open as a database has no writer to wait for.
    let Ok(conn) = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE) else {
        return Ok(None);
    };
    conn.busy_timeout(wait)?;
    match conn.execute_batch("BEGIN IMMEDIATE") {
        Ok(()) => Ok(Some(conn)),
        Err(error) if busy::is_busy(&error) => {
            Err(KbError::Refused(
                "another process is writing the index, so the rebuild was not put in its place; run the command again".into(),
            ))
        }
        // Not a database, or malformed: nothing of it is worth waiting for.
        Err(_) => Ok(None),
    }
}

/// [`replace`], waiting at most `wait` for a writer of the live index.
///
/// The rename happens under the old file's write lock (#1221). SQLite
/// keeps a write's rollback journal at `<file>-journal`: renamed over
/// while another process is in the middle of a write, the new file would
/// have that journal beside it, and the next process to open it would
/// roll the old file's pages back into the new one. A process that still
/// has the old file open afterwards cannot begin a write there: SQLite
/// refuses to open a journal for a file that is no longer at its path
/// (`SQLITE_READONLY_DBMOVED`; `tests/index_swap.rs` holds it to that).
pub fn replace_within(file: &Path, temporary: &Path, wait: Duration) -> Result<()> {
    let held = match hold(file, wait) {
        Ok(held) => held,
        Err(error) => {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "best-effort cleanup of a rebuild that is not used"
            )]
            let _ = std::fs::remove_file(temporary);
            return Err(error);
        }
    };
    let done = replace_held(file, temporary);
    drop(held);
    done
}

/// [`replace`] for a caller that holds the old file's write lock already
/// (a verify's repair, which confirms the generation under it).
pub fn replace_held(file: &Path, temporary: &Path) -> Result<()> {
    if file.exists() {
        let conn = Connection::open(temporary)?;
        let keep = format!(
            "ATTACH DATABASE {} AS old;
             INSERT OR IGNORE INTO cite_checks SELECT c.* FROM old.cite_checks c
               JOIN old.citations o ON o.path = c.path AND o.ord = c.ord
               JOIN main.citations n ON n.path = c.path AND n.ord = c.ord
               WHERE o.raw = n.raw;
             DETACH DATABASE old;",
            quote(&file.to_string_lossy())
        );
        #[expect(
            clippy::let_underscore_must_use,
            reason = "cache carry-over; misses are recomputed"
        )]
        let _ = conn.execute_batch(&keep);
    }
    std::fs::File::open(temporary)?.sync_all()?;
    std::fs::rename(temporary, file)?;
    Ok(())
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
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
