//! A sibling work tree's index (#1357): where one may be found, and its
//! bytes copied.
//!
//! The work trees of one repository share one common Git directory, and
//! each has its index under its own Git directory inside it. Only those
//! directories are looked at: `<common>/writfold` and
//! `<common>/worktrees/<name>/writfold`, with `<common>` derived from this
//! work tree's own Git directory and checked against its shape, so that no
//! file can send the search elsewhere. Below `<common>` no link is
//! followed. The index of another repository is in another common
//! directory and is never read.
use super::busy;
use super::place::Place;
use super::schema::{EXTRACTOR, SCHEMA};
use crate::workspace::Repo;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::fs::File;
use std::io::Read;
use std::os::unix::fs::FileExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How much is copied between two looks at the deadline.
const CHUNK: u64 = 32 << 20;

/// Another work tree's index.
#[derive(Clone, Debug)]
pub struct Sibling {
    /// The file its pointer names.
    pub file: PathBuf,
    /// The work tree it belongs to, for the reader of a note.
    pub tree: PathBuf,
    pub bytes: u64,
    written: SystemTime,
    git_dir: PathBuf,
    common: PathBuf,
    /// The device and inode of the file when it was found.
    node: (u64, u64),
}

/// The common Git directory of `git_dir`: itself, or for a linked work
/// tree the directory two above it, when its `commondir` file says just
/// that. Any other `commondir` gives `None`.
fn common(git_dir: &Path) -> Option<PathBuf> {
    let Ok(said) = std::fs::read_to_string(git_dir.join("commondir")) else {
        return Some(git_dir.to_path_buf());
    };
    let above = git_dir.parent().filter(|p| p.ends_with("worktrees"))?;
    let above = above.parent()?;
    let named = std::fs::canonicalize(git_dir.join(said.trim_end_matches('\n'))).ok()?;
    (named == above).then(|| above.to_path_buf())
}

/// A directory that is one, not a link to one.
fn is_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// The work tree of the Git directory `git_dir`, as far as it can be said:
/// only shown, never opened.
fn tree_of(git_dir: &Path, common: &Path) -> PathBuf {
    let named = match git_dir == common {
        true => Some(git_dir.to_path_buf()),
        false => std::fs::read_to_string(git_dir.join("gitdir"))
            .ok()
            .map(|text| PathBuf::from(text.trim_end_matches('\n'))),
    };
    match named {
        Some(dot) if dot.ends_with(".git") => dot.parent().map_or(dot.clone(), Path::to_path_buf),
        _ => git_dir.to_path_buf(),
    }
}

/// The index the pointer of `place`'s name in `git_dir` names, when the
/// pointer and the file are plain files of that directory.
fn in_git_dir(place: &Place, git_dir: &Path, common: &Path) -> Option<Sibling> {
    let dir = git_dir.join("writfold");
    if !is_dir(&dir) {
        return None;
    }
    let pointer = dir.join(place.pointer().file_name()?);
    if !std::fs::symlink_metadata(&pointer).is_ok_and(|m| m.is_file()) {
        return None;
    }
    let text = std::fs::read_to_string(&pointer).ok()?;
    let name = text.strip_suffix('\n').unwrap_or(&text);
    let file = place.ours(name).then(|| dir.join(name))?;
    let meta = std::fs::symlink_metadata(&file)
        .ok()
        .filter(|m| m.is_file())?;
    Some(Sibling {
        tree: tree_of(git_dir, common),
        bytes: meta.len(),
        written: meta.modified().ok()?,
        git_dir: git_dir.to_path_buf(),
        common: common.to_path_buf(),
        node: (meta.dev(), meta.ino()),
        file,
    })
}

/// Every index of another work tree of the repository of `git_dir` that
/// has this `place`'s root and build.
fn all(place: &Place, git_dir: &Path) -> Vec<Sibling> {
    let Some(common) = common(git_dir) else {
        return Vec::new();
    };
    let mut git_dirs = vec![common.clone()];
    let linked = common.join("worktrees");
    if is_dir(&linked) {
        for entry in std::fs::read_dir(&linked).into_iter().flatten().flatten() {
            if is_dir(&entry.path()) {
                git_dirs.push(entry.path());
            }
        }
    }
    git_dirs
        .iter()
        .filter(|other| other.as_path() != git_dir)
        .filter_map(|other| in_git_dir(place, other, &common))
        .collect()
}

/// A connection to the sibling's file: as a reader, which rolls a dead
/// writer's journal back into it. No link in its path is followed.
fn reader(file: &Path, wait: Duration) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let conn = Connection::open_with_flags(file, flags)?;
    conn.busy_timeout(wait)?;
    Ok(conn)
}

/// A `meta` value.
fn meta(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
        .optional()
}

/// Whether `conn` is on an index this build reads.
fn ours(conn: &Connection) -> rusqlite::Result<bool> {
    let is = |key, this| Ok::<_, rusqlite::Error>(meta(conn, key)?.as_deref() == Some(this));
    if !is("schema", SCHEMA)? || !is("extractor", EXTRACTOR)? {
        return Ok(false);
    }
    // A write-ahead log would hold part of the state in another file.
    let mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
    Ok(mode != "wal")
}

/// The sibling to take: the one whose index is at `head`, else the one
/// written last. One that cannot be read now counts as at no head.
pub fn choose(place: &Place, git_dir: &Path, head: Option<&str>) -> Option<Sibling> {
    let mut found = all(place, git_dir);
    found.sort_by(|a, b| b.written.cmp(&a.written).then(a.file.cmp(&b.file)));
    if found.len() > 1 && head.is_some() {
        let at_head = |s: &&Sibling| {
            let said = reader(&s.file, busy::BRIEF_WAIT).and_then(|c| meta(&c, "head"));
            matches!((said, head), (Ok(Some(said)), Some(head)) if said == head)
        };
        if let Some(best) = found.iter().find(at_head) {
            return Some(best.clone());
        }
    }
    found.into_iter().next()
}

/// The bytes of the index that a command in this work tree would take
/// over, for the words of a hook that found none here: the one written
/// last. Nothing is opened.
pub fn takes(repo: &Repo) -> Option<u64> {
    let place = Place::of(repo).ok()?;
    let found = all(&place, &repo.git_dir);
    found
        .into_iter()
        .max_by_key(|sibling| sibling.written)
        .map(|sibling| sibling.bytes)
}

/// The bytes a takeover handles in a second, roughly: what its time is
/// told from.
const BYTES_PER_SECOND: u64 = 100 * 1000 * 1000;

/// What a takeover of an index of `bytes` does and how long it takes, as
/// the words after `writfold kb brief` or "that command".
pub fn said(bytes: u64) -> String {
    format!(
        "takes over another work tree's index ({} MB) instead of building one, in about {} s",
        bytes / 1_000_000,
        bytes.div_ceil(BYTES_PER_SECOND).max(1)
    )
}

/// Why nothing was copied.
#[derive(Debug)]
pub enum NotCopied {
    /// The sibling cannot be read now, or is not what it should be: build.
    Sibling(String),
    /// The deadline passed.
    Late,
    /// Writing the copy failed here.
    Io(std::io::Error),
}

/// Whether the file at `path` is the one `opened` holds, and no link.
fn same_file(path: &Path, opened: &File) -> bool {
    let (Ok(at), Ok(held)) = (std::fs::symlink_metadata(path), opened.metadata()) else {
        return false;
    };
    at.is_file() && (at.dev(), at.ino()) == (held.dev(), held.ino())
}

impl Sibling {
    /// The name of the index file.
    pub fn name(&self) -> String {
        let name = self.file.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    /// Whether the pointer it was found by still names this file.
    pub fn still(&self, place: &Place) -> bool {
        in_git_dir(place, &self.git_dir, &self.common)
            .is_some_and(|now| now.file == self.file && now.node == self.node)
    }

    /// A connection to the file, when it is an index this build reads.
    /// `None` when it is something else; a sibling that stays busy for
    /// `wait` is an error.
    pub fn read(&self, wait: Duration) -> rusqlite::Result<Option<Connection>> {
        let conn = reader(&self.file, wait)?;
        Ok(ours(&conn)?.then_some(conn))
    }

    /// Copy the file's bytes to the new file `to`, under a read
    /// transaction on it: in rollback-journal mode no writer changes the
    /// file while a reader holds it, so the bytes are one committed state.
    /// The sibling is waited for `wait`. `late` is asked between chunks,
    /// and `probe` is called with `copied` after each one.
    ///
    /// POSIX locks are a process's and a file's: closing any descriptor of
    /// the file drops them all. So no other connection of this process is
    /// on the sibling's file while this one is copied: one that closed
    /// would take the lock from under the copy, and `from` closed early
    /// would do the same. A caller makes the copy current only while the
    /// sibling is [`Sibling::still`] the one copied.
    ///
    /// The copy is `io::copy`, which asks the kernel to copy the range:
    /// a file system that can share the blocks does so.
    pub fn copy(
        &self,
        to: &Path,
        wait: Duration,
        late: &dyn Fn() -> bool,
        probe: &dyn Fn(&str),
    ) -> Result<(), NotCopied> {
        let unread = |e: rusqlite::Error| NotCopied::Sibling(e.to_string());
        let Some(conn) = self.read(wait).map_err(unread)? else {
            return Err(NotCopied::Sibling("no index of this build".into()));
        };
        conn.execute_batch("BEGIN").map_err(unread)?;
        // The first read takes the lock the copy is made under; what it
        // is asked under that lock is what is copied.
        if !ours(&conn).map_err(unread)? {
            return Err(NotCopied::Sibling("no index of this build".into()));
        }
        // Closing a descriptor of a file drops this process's POSIX locks
        // on it, so this one is closed only when the copy is done.
        let mut from = File::open(&self.file).map_err(|e| NotCopied::Sibling(e.to_string()))?;
        if !same_file(&self.file, &from) {
            return Err(NotCopied::Sibling("the file is not at its name".into()));
        }
        let stated = Stated::of(&from)?;
        let mut out = File::create_new(to).map_err(NotCopied::Io)?;
        loop {
            if late() {
                return Err(NotCopied::Late);
            }
            let chunk = std::io::copy(&mut (&mut from).take(CHUNK), &mut out);
            if chunk.map_err(NotCopied::Io)? == 0 {
                break;
            }
            probe("copied");
        }
        // No writer of SQLite can have changed it under the lock: this is
        // of a lock the file system does not keep, and of other programs.
        let copied = out.metadata().map_err(NotCopied::Io)?.len();
        if Stated::of(&from)? != stated || copied != stated.bytes {
            return Err(NotCopied::Sibling("the file changed under the copy".into()));
        }
        drop(from);
        conn.execute_batch("COMMIT").map_err(unread)
    }
}

/// What the file says of itself: the header SQLite writes, with its change
/// counter and its count of pages, and the length.
#[derive(PartialEq)]
struct Stated {
    header: [u8; HEADER],
    bytes: u64,
}

/// The bytes of an SQLite database's header.
const HEADER: usize = 100;

impl Stated {
    /// Read `file`'s header. Refused unless it is a database in
    /// rollback-journal mode that holds just the pages it counts, a count
    /// its last writer set.
    fn of(file: &File) -> Result<Self, NotCopied> {
        let short = |why: &str| NotCopied::Sibling(format!("the file {why}"));
        let mut header = [0; HEADER];
        file.read_exact_at(&mut header, 0)
            .map_err(|e| short(&format!("has no whole header: {e}")))?;
        let bytes = file
            .metadata()
            .map_err(|e| NotCopied::Sibling(e.to_string()))?
            .len();
        let word = |at: usize| u32::from_be_bytes(std::array::from_fn(|i| header[at + i]));
        // A page size of 65,536 is written as 1.
        let page = match u16::from_be_bytes([header[16], header[17]]) {
            1 => 1 << 16,
            size => u64::from(size),
        };
        let rollback = header.starts_with(b"SQLite format 3\0") && header[18..20] == [1, 1];
        let counted = word(92) == word(24) && u64::from(word(28)) * page == bytes;
        match rollback && counted {
            true => Ok(Self { header, bytes }),
            false => Err(short("does not hold what its header states")),
        }
    }
}
