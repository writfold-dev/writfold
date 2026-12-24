//! A work tree without an index takes over a sibling work tree's (#1357):
//! a copy of its file, brought to this tree by a refresh, in a temporary
//! that is put in place as a build is ([`super::place`]).
//!
//! A takeover is a build whose first content is the sibling's file at the
//! pin that file states. A refresh reads the paths that differ between two
//! pins of one work tree. Two work trees can also differ where no pin shows
//! it: a sparse checkout, a bit that keeps Git from looking at a file, a
//! checkout filter or line-ending setting of one tree. So every KB file of
//! this tree is read and compared with the copy's row of it, and those
//! that differ are derived again, whatever the pins say
//! (`spec/KbCopy.tla`).
use super::build::digest;
use super::place::{self, Place};
use super::sibling::{self, NotCopied, Sibling};
use super::{
    Opened, Snapshot, connect, input, listed, observe, partial::Partial, refresh, space, stat,
};
use crate::error::{KbError, Result};
use crate::index::{IndexState, busy};
use crate::workspace::{Repo, Workspace};
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;
use writfold_runtime::git::GitExecutable;

/// How often the copy is refreshed again because the KB changed.
const ROUNDS: usize = 3;

/// The `meta` key that names the work tree an index was taken from.
pub const TAKEN_FROM: &str = "taken_from";

/// The room a refresh of the copy needs at least, beyond the copy.
const REFRESH_ROOM: u64 = 64 << 20;

/// What bounds a takeover.
pub struct Bounds<'a> {
    /// How long a busy sibling is waited for.
    pub wait: Duration,
    /// The free bytes of a directory's file system.
    pub free: &'a dyn Fn(&Path) -> std::io::Result<u64>,
}

impl Bounds<'static> {
    /// A command's bounds: it waits for a sibling as a read waits.
    pub fn command() -> Self {
        Self {
            wait: busy::READ_WAIT,
            free: &writfold_runtime::fs::free_bytes,
        }
    }
}

/// Whether the index directory has room for a copy of `bytes` and for its
/// refresh, a quarter of it.
pub fn fits(bytes: u64, free: u64) -> bool {
    free >= bytes.saturating_add((bytes / 4).max(REFRESH_ROOM))
}

fn full(dir: &Path) -> KbError {
    let full = std::io::Error::from(std::io::ErrorKind::StorageFull);
    match space::named::<()>(Err(full.into()), dir) {
        Err(error) => error,
        Ok(()) => KbError::Full(dir.display().to_string()),
    }
}

/// Take a sibling's index over into `place`, at the state the KB is in.
/// `None`: there is none to take, and the caller builds. The caller holds
/// the build lock, where there is one.
///
/// A disk without room for the copy is an error, and nothing is built
/// either: a build needs the same room.
pub fn take(
    (ws, repo, git): (&Workspace, &Repo, &GitExecutable<'_>),
    (place, probe): (&Place, &dyn Fn(&str)),
    snapshot: &Snapshot,
    bounds: &Bounds<'_>,
) -> Result<Option<Opened>> {
    let head = snapshot.pin.head.as_deref();
    let Some(from) = sibling::choose(place, &repo.git_dir, head) else {
        return Ok(None);
    };
    // A file system that does not say is asked again by the write.
    if (bounds.free)(place.dir()).is_ok_and(|free| !fits(from.bytes, free)) {
        return Err(full(place.dir()));
    }
    let temporary = place.temporary("sibling");
    let _partial = Partial(&temporary);
    match from.copy(&temporary, bounds.wait, &|| false, probe) {
        Ok(()) => {}
        Err(NotCopied::Sibling(_) | NotCopied::Late) => return Ok(None),
        Err(NotCopied::Io(error)) => {
            return space::named(Err(error.into()), place.dir());
        }
    }
    space::sort_beside(place.dir());
    let kb = (ws, repo, git);
    let brought = space::named(brought(kb, &temporary, &from, snapshot, probe), place.dir());
    let (pin, derived) = match brought {
        Ok(Some(brought)) => brought,
        // A copy that cannot be read or refreshed is no index: build.
        Ok(None) => return Ok(None),
        Err(KbError::Sqlite(error)) if busy::unusable(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    let file = place.put_probed(&temporary, place::SWAP_WAIT, probe)?;
    Ok(Some(Opened {
        conn: connect(&file)?,
        pin,
        state: IndexState::Refreshed(derived),
        file: Some(file),
        taken: Some(from.tree),
    }))
}

/// A command's takeover, before it builds: when there is no index in
/// `place`, one of a sibling's, at the state the KB is in.
pub fn before_build(
    kb: (&Workspace, &Repo, &GitExecutable<'_>),
    (place, probe): (&Place, &dyn Fn(&str)),
    snapshot: &Snapshot,
) -> Result<Option<Opened>> {
    if place.current().is_some_and(|file| file.exists()) {
        return Ok(None);
    }
    take(kb, (place, probe), snapshot, &Bounds::command())
}

/// Check the copy and refresh it to the KB's state: the pin it is at then
/// and the files derived. `None`: it cannot be brought there.
fn brought(
    (ws, repo, git): (&Workspace, &Repo, &GitExecutable<'_>),
    temporary: &Path,
    from: &Sibling,
    snapshot: &Snapshot,
    probe: &dyn Fn(&str),
) -> Result<Option<(super::Pin, usize)>> {
    let mut conn = connect(temporary)?;
    let said: String = conn.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))?;
    if said != "ok" {
        return Ok(None);
    }
    // Only this process has the file, as with a build that catches up.
    conn.pragma_update(None, "journal_mode", "MEMORY")?;
    conn.execute(
        "INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)",
        (TAKEN_FROM, from.tree.to_string_lossy()),
    )?;
    let mut now = snapshot.clone();
    let mut derived = 0;
    for _ in 0..ROUNDS {
        let paths = listed(repo, git)?;
        let seen = stat::take(&ws.root, &paths);
        let differ = differing(&conn, &ws.root, &paths)?;
        probe("compared");
        let outcome = refresh::refresh_also(&mut conn, (ws, repo, git), &now, &differ, &|_| {})?;
        match outcome {
            refresh::Outcome::Done(count) => {
                derived += count;
                if stat::written(&ws.root, &seen).is_empty() {
                    return Ok(Some((now.pin, derived)));
                }
            }
            // Nothing was written, so the KB was not asked again.
            refresh::Outcome::Current => {
                let after = observe(ws, repo, git)?;
                if after.pin == now.pin && stat::written(&ws.root, &seen).is_empty() {
                    return Ok(Some((now.pin, derived)));
                }
            }
            refresh::Outcome::Moved(..) => {}
            refresh::Outcome::Rebuild | refresh::Outcome::Behind(..) => break,
        }
        now = observe(ws, repo, git)?;
    }
    Ok(None)
}

/// The paths whose bytes in the work tree are not what the index at
/// `conn` holds a digest of, the files that are only on one side included.
/// A file that cannot be read is always among them.
fn differing(conn: &Connection, root: &Path, paths: &[String]) -> Result<BTreeSet<String>> {
    let mut statement = conn.prepare("SELECT path, sha256 FROM files")?;
    let mut held = statement
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<BTreeMap<String, Vec<u8>>>>()?;
    let mut differ = BTreeSet::new();
    for path in paths {
        let fresh = input(root, path.clone());
        let same = match (&fresh, held.remove(path)) {
            (None, None) => true,
            (Some(file), Some(stored)) => file.bytes.is_ok() && digest(&file.bytes) == stored,
            _ => false,
        };
        if !same {
            differ.insert(path.clone());
        }
    }
    differ.extend(held.into_keys());
    Ok(differ)
}

/// The work tree the index at `conn` was taken from, if it was.
pub fn taken_from(conn: &Connection) -> Result<Option<PathBuf>> {
    Ok(super::verify::note(conn, TAKEN_FROM)?.map(PathBuf::from))
}
