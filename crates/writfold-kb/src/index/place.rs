//! Where the index is (#1226): a file of its own for each rebuild, found
//! through a pointer file. No database file is ever renamed over or given
//! a name that was used before, so a rollback journal's path belongs to
//! one file for ever: no process can find another file's journal beside
//! the file it holds.
//!
//! - `kb-index-<root>-<build>.current`: one line, the name of the current
//!   index file; replaced only by rename of a synced temporary.
//! - `kb-index-<root>-<build>.<gen>.sqlite`: an index, complete and synced
//!   before it has this name. `<gen>` is `<nanoseconds>-<pid>-<n>`.
//! - `kb-index-<root>.build.lock`: one builder at a time ([`super::lock`]).
//! - `.kb-tmp-<what>-<pid>-<n>.tmp`: a build, a copy or a pointer not yet
//!   in place, made by a process that holds the build lock.
//! - `.kb-scratch-<what>-<gen>.tmp`: a file of a process that holds no
//!   build lock (a check), which a build must not take ([`super::sweep`]).
//!
//! `<build>` names the schema and the extractor, so a binary with another
//! of either keeps an index of its own. A file is only ever unlinked under
//! its own SQLite write lock: taking it rolls a dead writer's journal back
//! into the file, so a process that still holds the file reads it whole,
//! and SQLite refuses it a new write (`SQLITE_READONLY_DBMOVED`).
use super::{busy, hex, schema};
use crate::error::{KbError, Result};
use crate::workspace::Repo;
use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long a finished rebuild waits for a writer of the current index
/// before it gives up its place. The wait holds no lock of the current
/// index, so nobody waits behind it.
pub const SWAP_WAIT: Duration = Duration::from_secs(30);

/// Pointer reads before a moving pointer is taken for no index.
pub const RESOLVES: usize = 5;

static NEXT: AtomicU64 = AtomicU64::new(0);

/// The note that a hook's view over a sibling's index was too slow here
/// (#1357, [`super::lens`]). An index put in place removes it.
pub const SLOW_VIEW: &str = "sibling-view-slow";

/// The index files of one KB root for this binary's schema and extractor.
pub struct Place {
    pub(super) dir: PathBuf,
    /// `kb-index-<root>`.
    pub(super) root: String,
    /// `kb-index-<root>-<build>`.
    pub(super) stem: String,
    /// Sync a directory, so that a rename in it is on disk.
    sync: fn(&Path) -> std::io::Result<()>,
}

fn sync_directory(dir: &Path) -> std::io::Result<()> {
    std::fs::File::open(dir)?.sync_all()
}

impl Place {
    pub fn of(repo: &Repo) -> Result<Self> {
        Self::named(
            &repo.git_dir,
            &repo.prefix,
            schema::SCHEMA,
            schema::EXTRACTOR,
        )
    }

    /// [`Place::of`] for a schema and an extractor that are not this
    /// binary's (tests of two versions side by side).
    pub fn named(git_dir: &Path, prefix: &str, schema: &str, extractor: &str) -> Result<Self> {
        let dir = git_dir.join("writfold");
        std::fs::create_dir_all(&dir)?;
        let root = hex(&Sha256::digest(prefix.as_bytes()));
        let build = hex(&Sha256::digest(format!("{schema}\n{extractor}").as_bytes()));
        let root = format!("kb-index-{}", &root[..12]);
        let stem = format!("{root}-{}", &build[..8]);
        Ok(Self {
            dir,
            root,
            stem,
            sync: sync_directory,
        })
    }

    /// This place on a file system that syncs a directory as `sync` does
    /// (the fault test: one that cannot).
    #[must_use]
    pub fn syncing(mut self, sync: fn(&Path) -> std::io::Result<()>) -> Self {
        self.sync = sync;
        self
    }

    /// The place an index file at `file` belongs to, from its name.
    pub fn beside(file: &Path) -> Option<Self> {
        let name = file.file_name()?.to_str()?;
        let stem = name.strip_suffix(".sqlite")?.split_once('.')?.0;
        let root = stem.rsplit_once('-')?.0;
        Some(Self {
            dir: file.parent()?.to_path_buf(),
            root: root.to_owned(),
            stem: stem.to_owned(),
            sync: sync_directory,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn pointer(&self) -> PathBuf {
        self.dir.join(format!("{}.current", self.stem))
    }

    /// The lock of whoever builds an index of this root.
    pub fn build_lock(&self) -> PathBuf {
        self.dir.join(format!("{}.build.lock", self.root))
    }

    /// A temporary file no other build, copy or thread uses. Only for a
    /// process that holds the build lock: the next holder's sweep takes
    /// every file of this name.
    pub fn temporary(&self, what: &str) -> PathBuf {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        self.dir
            .join(format!(".kb-tmp-{what}-{}-{n}.tmp", std::process::id()))
    }

    /// A file for a process that holds no build lock (a check's copy):
    /// a name no file has had, which a sweep takes only when nothing has
    /// written it for seven days. Its maker removes it, best right after
    /// opening it, so that a kill leaves nothing.
    pub fn scratch(&self, what: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        self.dir.join(format!(
            ".kb-scratch-{what}-{nanos:x}-{}-{n}.tmp",
            std::process::id()
        ))
    }

    /// Whether `name` is an index file name of this root and build.
    pub(super) fn ours(&self, name: &str) -> bool {
        name.strip_prefix(self.stem.as_str())
            .and_then(|rest| rest.strip_prefix('.'))
            .and_then(|rest| rest.strip_suffix(".sqlite"))
            .is_some_and(|generation| {
                !generation.is_empty()
                    && generation
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() || b == b'-')
            })
    }

    /// The file the pointer names; `None` when there is no pointer or its
    /// line is not a bare index file name of this root and build. The
    /// file may be gone by the time it is opened: read the pointer again.
    pub fn current(&self) -> Option<PathBuf> {
        let text = std::fs::read_to_string(self.pointer()).ok()?;
        let name = text.strip_suffix('\n').unwrap_or(&text);
        self.ours(name).then(|| self.dir.join(name))
    }

    /// A name no file has had.
    fn fresh(&self) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        self.dir.join(format!(
            "{}.{nanos:x}-{}-{n}.sqlite",
            self.stem,
            std::process::id()
        ))
    }

    /// Make the pointer name `file`: a synced temporary renamed over it,
    /// then the directory synced, so that the name is on disk before the
    /// previous file is unlinked.
    ///
    /// An error means the pointer is as it was. `false` means the pointer
    /// names `file` for every process and the directory could not be
    /// synced (some file systems cannot): there is no way back from the
    /// rename, and the old name may be what a power cut leaves, so the
    /// caller keeps the previous file.
    fn point(&self, file: &Path, probe: &dyn Fn(&str)) -> Result<bool> {
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| KbError::Refused("the index file has no name".into()))?;
        let temporary = self.temporary("pointer");
        let renamed = (|| -> std::io::Result<()> {
            let mut out = std::fs::File::create(&temporary)?;
            out.write_all(format!("{name}\n").as_bytes())?;
            out.sync_all()?;
            probe("written");
            std::fs::rename(&temporary, self.pointer())
        })();
        if let Err(error) = renamed {
            remove(&temporary);
            return Err(error.into());
        }
        Ok((self.sync)(&self.dir).is_ok())
    }

    /// Put the finished build at `temporary` in place and return its file.
    ///
    /// Under the write lock of the file the pointer names (read again
    /// under that lock, since another rebuild may have moved it) the build
    /// gets a name of its own, the pointer is replaced and the previous
    /// file unlinked. Past `wait` for a writer of the current file the
    /// build is removed and the command refused.
    pub fn put(&self, temporary: &Path, wait: Duration) -> Result<PathBuf> {
        self.put_probed(temporary, wait, &|_| {})
    }

    /// [`Place::put`] with the probe of [`Place::install_probed`].
    pub fn put_probed(
        &self,
        temporary: &Path,
        wait: Duration,
        probe: &dyn Fn(&str),
    ) -> Result<PathBuf> {
        let done = self.put_new(temporary, wait, probe);
        if done.is_err() {
            remove(temporary);
        }
        done
    }

    fn put_new(&self, temporary: &Path, wait: Duration, probe: &dyn Fn(&str)) -> Result<PathBuf> {
        for _ in 0..RESOLVES {
            let previous = self.current().filter(|file| file.exists());
            let held = match &previous {
                Some(file) => hold(file, wait)?,
                None => None,
            };
            // Another rebuild moved the pointer while this one waited.
            if self.current().filter(|file| file.exists()) != previous {
                continue;
            }
            let file = self.install_probed(previous.as_deref(), temporary, probe)?;
            drop(held);
            return Ok(file);
        }
        Err(KbError::Refused(
            "the index kept being replaced by other processes; run the command again".into(),
        ))
    }

    /// [`Place::put`] for a caller that holds the write lock of
    /// `previous` already (a verify's repair). `None`, with the build
    /// removed, when the pointer no longer names `previous`: a newer index
    /// is in place and an older rebuild must not replace it. Holding a
    /// file's write lock says nothing about the pointer, so it is read
    /// here, under that lock.
    pub fn put_held(&self, previous: &Path, temporary: &Path) -> Result<Option<PathBuf>> {
        if self.current().as_deref() != Some(previous) {
            remove(temporary);
            return Ok(None);
        }
        let done = self.install(Some(previous), temporary);
        if done.is_err() {
            remove(temporary);
        }
        done.map(Some)
    }

    /// The steps of a swap, for a caller that holds the write lock of
    /// `previous` (or found no index): the build gets its name, under a
    /// write lock of its own that it keeps until the pointer names it; the
    /// pointer is replaced; `previous` is unlinked, unless the pointer's
    /// new name is not surely on disk ([`Place::point`]): then it stays
    /// for a later sweep, and the command goes on with the new index.
    ///
    /// With no `previous` there is no lock to take, so two first builds
    /// that run without the build lock (a file system without locks) may
    /// both come here: each names its own whole file, the pointer ends on
    /// one of them, and the other is left for a sweep.
    pub fn install(&self, previous: Option<&Path>, temporary: &Path) -> Result<PathBuf> {
        self.install_probed(previous, temporary, &|_| {})
    }

    /// [`Place::install`]; `probe` is called with the name of each step
    /// just done (`built`, `named`, `written` for the pointer's temporary,
    /// `pointed`, `unlinked`), and the crash tests abort in it.
    pub fn install_probed(
        &self,
        previous: Option<&Path>,
        temporary: &Path,
        probe: &dyn Fn(&str),
    ) -> Result<PathBuf> {
        let new = Connection::open_with_flags(temporary, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        if let Some(previous) = previous {
            carry(&new, previous);
        }
        std::fs::File::open(temporary)?.sync_all()?;
        // No write follows, so no journal is made: the lock only tells a
        // sweep that this file has an owner.
        new.execute_batch("BEGIN IMMEDIATE")?;
        probe("built");
        let file = self.fresh();
        std::fs::rename(temporary, &file)?;
        probe("named");
        remove(&self.dir.join(SLOW_VIEW));
        let synced = match self.point(&file, probe) {
            Ok(synced) => synced,
            Err(error) => {
                remove(&file);
                return Err(error);
            }
        };
        probe("pointed");
        if let Some(previous) = previous
            && synced
        {
            remove(previous);
        }
        probe("unlinked");
        drop(new);
        Ok(file)
    }
}

pub(super) fn remove(path: &Path) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "best-effort removal of a file nothing names; a sweep takes what is left"
    )]
    let _ = std::fs::remove_file(path);
}

/// The write lock of the index at `file`, held on a connection of its
/// own. Taking it reads the file, which rolls a dead writer's journal back
/// into it; while it is held no other process is in the middle of a write
/// to it.
///
/// `None` only when nobody can be in the middle of a whole write: the
/// file is gone (the caller reads the pointer again), or SQLite finds it
/// is not a database or malformed ([`busy::damaged`]). Any other failure
/// (the file cannot be opened or written, an IO error) is an error, and
/// the file is left as it is.
pub(super) fn hold(file: &Path, wait: Duration) -> Result<Option<Connection>> {
    let unlocked = |why: &dyn std::fmt::Display| {
        KbError::Mismatch(format!(
            "{} could not be locked for writing ({why}), so it was left as it is and no \
             rebuild was put in its place",
            file.display()
        ))
    };
    let conn = match Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE) {
        Ok(conn) => conn,
        Err(_) if !file.exists() => return Ok(None),
        Err(error) => return Err(unlocked(&error)),
    };
    // SQLite opens a file that cannot be written read-only, and then
    // begins a write transaction on it without taking a lock.
    if conn.is_readonly(rusqlite::MAIN_DB)? {
        return Err(unlocked(&"the file cannot be written"));
    }
    conn.busy_timeout(wait)?;
    match conn.execute_batch("BEGIN IMMEDIATE") {
        Ok(()) => Ok(Some(conn)),
        Err(error) if busy::is_busy(&error) => Err(KbError::Refused(
            "another process is writing the index, so the rebuild was not put in its place; run the command again".into(),
        )),
        Err(error) if busy::damaged(&error) => Ok(None),
        Err(error) => Err(unlocked(&error)),
    }
}

/// Carry the cached verdicts of citations whose token text is unchanged
/// from `previous` into the build open as `new`. A miss is recomputed.
fn carry(new: &Connection, previous: &Path) {
    let keep = format!(
        "ATTACH DATABASE '{}' AS old;
         INSERT OR IGNORE INTO cite_checks SELECT c.* FROM old.cite_checks c
           JOIN old.citations o ON o.path = c.path AND o.ord = c.ord
           JOIN main.citations n ON n.path = c.path AND n.ord = c.ord
           WHERE o.raw = n.raw;",
        previous.to_string_lossy().replace('\'', "''")
    );
    #[expect(
        clippy::let_underscore_must_use,
        reason = "cache carry-over; misses are recomputed"
    )]
    let _ = new.execute_batch(&keep);
    #[expect(
        clippy::let_underscore_must_use,
        reason = "nothing is attached when the attach failed"
    )]
    let _ = new.execute_batch("DETACH DATABASE old");
}
