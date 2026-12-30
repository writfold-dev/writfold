//! Incremental refresh, keyed by the Git commit and the dirty set.
//!
//! The changed paths are those `diff-tree` reports between the stored and
//! the current HEAD, plus the union of the stored and current dirty sets.
//! Each is re-read; one whose digest still equals its `files` row is left
//! alone. The rest have their Phase A rows replaced (or removed, when the
//! path is no longer an input), then Phase B is recomputed in full, all in
//! one `BEGIN IMMEDIATE` transaction that also moves the stored snapshot.
//!
//! The refresh reads first and derives after (#1272): the bytes of the
//! changed files are read into memory, the KB is observed again, and only
//! that read has to meet no edit. What is then derived from the bytes it
//! holds is the derivation of the KB as it was observed, whatever the KB
//! does meanwhile, and nothing derived is thrown away for an edit
//! elsewhere ([`write`]).
//!
//! Readers go on reading while that transaction derives (#1246): it keeps the
//! pages it changed in memory ([`WRITE_CACHE_KIB`]) and writes the file
//! only in its commit. With SQLite's default cache of 2 MiB, a changed
//! file of some megabytes filled the cache at once; each time, SQLite
//! synced the journal and wrote pages into the database file, and from
//! the first such write the refresher held the exclusive lock until its
//! commit: readers were shut out for the whole refresh, and the refresh
//! made a hundred syncs where it needs four.
use super::busy::is_busy;
use super::wait::write_waits;
use super::{Pin, Snapshot, listed, snapshot_meta};
use crate::error::Result;
use crate::layout::classify;
use crate::workspace::{CANCELLED, Repo, Workspace, budgets};
use files::Fetched;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use std::collections::BTreeSet;
use writfold_core::publish::{Publish, derived};
use writfold_runtime::git::{GitExecutable, kb_diff_tree};

mod files;
mod graph;

pub use files::hold_at_most;

/// The page cache of a connection while it holds a refresh's write
/// transaction: 256 MiB. Measured on a 960 MB index, a 12.7 MB file
/// changed: 4 syncs and 282 MB written, where the default made 154 and
/// 2,486 MB; the process peaked at 384 MB against 232 MB. 64 MiB was not
/// enough for that file. Past the bound SQLite writes ahead of the commit
/// as before. Readers and the connection after the refresh keep the
/// default.
const WRITE_CACHE_KIB: i64 = 256 * 1024;

pub enum Outcome {
    /// The stored index is at the snapshot already.
    Current,
    /// Refreshed; the number of files re-derived, and the snapshot the
    /// index is at: the one asked for, or a later one that the read
    /// caught up with ([`CATCH_UPS`]).
    Done(usize, Box<Snapshot>),
    /// The write lock was busy: the stored pin and the changed-path count.
    Behind(Pin, usize),
    /// The stored head is unknown here (or there is none): rebuild.
    Rebuild,
    /// The KB changed while the refresh read it, in each of its rounds
    /// ([`CATCH_UPS`]): nothing was stored; observe again. The stored pin
    /// and the changed-path count, for an answer from the index as it is
    /// when no round is left (#1238).
    Moved(Pin, usize),
    /// A hook of the guard does not derive a change of so many references
    /// ([`files::REFERENCES`]): nothing was written and the write lock was
    /// not taken. The stored pin and the changed-path count.
    Many(Pin, usize),
    /// A hook of the guard used up its time before the refresh was done
    /// ([`super::wait::overdue`], #1272): nothing was stored. The
    /// changed-path count.
    Late(usize),
}

/// The snapshot an index was derived at, from its `meta` rows.
pub(super) struct Stored {
    pub(super) pin: Pin,
    dirty: Vec<String>,
}

/// The snapshot the index on `conn` is at, its rows read in one
/// transaction; `None` when it names none.
pub(super) fn base(conn: &Connection) -> Result<Option<Stored>> {
    let tx = conn.unchecked_transaction()?;
    stored(&tx)
}

fn stored(conn: &Connection) -> Result<Option<Stored>> {
    let read = |key: &str| -> Result<Option<String>> {
        Ok(conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    };
    let (Some(digest), Some(head), Some(set)) = (read("pin")?, read("head")?, read("dirty_set")?)
    else {
        return Ok(None);
    };
    let dirty: Vec<String> = set
        .lines()
        .filter_map(|line| line.split_once('\0').map(|(path, _)| path.to_owned()))
        .collect();
    Ok(Some(Stored {
        pin: Pin {
            head: (head != "none").then_some(head),
            dirty: dirty.len(),
            digest,
        },
        dirty,
    }))
}

/// Paths that may differ between the stored snapshot and `now`, or `None`
/// when the stored head cannot be compared with the current one.
fn changed(
    repo: &Repo,
    git: &GitExecutable<'_>,
    old: &Stored,
    now: &Snapshot,
) -> Result<Option<BTreeSet<String>>> {
    let mut paths = BTreeSet::new();
    if old.pin.head != now.pin.head {
        let (Some(from), Some(to)) = (&old.pin.head, &now.pin.head) else {
            return Ok(None);
        };
        let pathspec = repo.pathspec();
        let Some(diff) = kb_diff_tree(
            git,
            repo.reads(),
            from,
            to,
            pathspec,
            budgets()?,
            &CANCELLED,
        )?
        else {
            return Ok(None);
        };
        paths.extend(
            diff.iter()
                .filter_map(|p| p.strip_prefix(repo.prefix.as_str()))
                .filter(|p| classify(p).is_some())
                .map(str::to_owned),
        );
    }
    paths.extend(old.dirty.iter().cloned());
    paths.extend(now.dirty.iter().map(|(path, _)| path.clone()));
    Ok(Some(paths))
}

/// Bring the index on `conn` to the snapshot `now`. `probe` is called
/// with `stored` when the stored pin is read and the write lock is not
/// yet taken, with `file` before each changed file is read, with `read`
/// when the changed files are read and the KB is not yet observed again
/// (a test puts a file back there), with `derive` before each file that
/// is derived from the bytes held, and with `derived` when every change
/// is made and nothing is committed yet (a test reads the index there,
/// as another process would).
///
/// In a hook of the guard the refresh ends with the hook's time for work
/// ([`super::wait::overdue`], #1272), looked at at `file`, `read`,
/// `derive` and `derived`: nothing is stored then ([`Outcome::Late`]).
pub fn refresh(
    conn: &mut Connection,
    kb: (&Workspace, &Repo, &GitExecutable<'_>),
    now: &Snapshot,
    probe: &dyn Fn(&str),
) -> Result<Outcome> {
    refresh_also(conn, kb, now, &BTreeSet::new(), probe)
}

/// [`refresh`], which derives the files `also` again whatever the
/// snapshots say of them: files that were written while a build read them
/// ([`super::stat`]).
pub fn refresh_also(
    conn: &mut Connection,
    (ws, repo, git): (&Workspace, &Repo, &GitExecutable<'_>),
    now: &Snapshot,
    also: &BTreeSet<String>,
    probe: &dyn Fn(&str),
) -> Result<Outcome> {
    let Some(old) = stored(conn)? else {
        return Ok(Outcome::Rebuild);
    };
    if old.pin.digest == now.pin.digest && also.is_empty() {
        return Ok(Outcome::Current);
    }
    // Before the lock, so that it is held for the write alone.
    let Some(read) = to_read((repo, git), &old, now, also)? else {
        return Ok(Outcome::Rebuild);
    };
    if super::wait::work_left().is_some() {
        match files::many(conn, ws, (&read.0, &read.1))? {
            Some(true) => return Ok(Outcome::Many(old.pin, read.0.len())),
            Some(false) => {}
            None => return Ok(Outcome::Late(read.0.len())),
        }
    }
    probe("stored");
    // The commit waits for readers to leave and keeps new ones out meanwhile.
    write_waits(conn)?;
    let tx = match conn.transaction_with_behavior(TransactionBehavior::Immediate) {
        Ok(tx) => tx,
        Err(error) if is_busy(&error) => return Ok(Outcome::Behind(old.pin, read.0.len())),
        Err(error) => return Err(error.into()),
    };
    // Another process may have refreshed while this one waited for the
    // lock. When the index is at the snapshot, there is nothing to do.
    // When it is at a third pin, the files to read are those that differ
    // from that one: a file the other process derived and that was put
    // back since is in neither set computed before (#1332).
    let Some(inside) = stored(&tx)? else {
        return Ok(Outcome::Rebuild);
    };
    if also.is_empty() && inside.pin.digest == now.pin.digest {
        return Ok(Outcome::Current);
    }
    let (old, (paths, members)) = if inside.pin.digest == old.pin.digest {
        (old, read)
    } else {
        match to_read((repo, git), &inside, now, also)? {
            Some(read) => (inside, read),
            None => return Ok(Outcome::Rebuild),
        }
    };
    // The changed pages stay in memory until the commit, so that readers
    // are not shut out while this derives.
    let cache: i64 = tx.query_row("PRAGMA cache_size", [], |r| r.get(0))?;
    tx.pragma_update(None, "cache_size", -WRITE_CACHE_KIB)?;
    let outcome = write(tx, (ws, repo, git), (&old, now), (&paths, &members), probe);
    conn.pragma_update(None, "cache_size", cache)?;
    outcome
}

/// The paths a refresh from `old` to `now` reads, with `also`, and the
/// members of the KB; `None` when Git cannot compare the two.
pub(super) fn to_read(
    (repo, git): (&Repo, &GitExecutable<'_>),
    old: &Stored,
    now: &Snapshot,
    also: &BTreeSet<String>,
) -> Result<Option<(BTreeSet<String>, BTreeSet<String>)>> {
    let Some(mut paths) = changed(repo, git, old, now)? else {
        return Ok(None);
    };
    paths.extend(also.iter().cloned());
    // Membership is decided by Git, exactly as a rebuild decides it.
    let members: BTreeSet<String> = if paths.is_empty() {
        BTreeSet::new()
    } else {
        listed(repo, git)?.into_iter().collect()
    };
    Ok(Some((paths, members)))
}

/// How often a refresh whose read met an edit reads again, in the same
/// transaction: the write lock is held meanwhile.
const CATCH_UPS: usize = 5;

/// The write of a refresh, in the transaction `tx`: read the changed
/// paths, observe again, derive from what was read, recompute the graph
/// and commit.
///
/// The bytes of the changed files are read into memory, and the KB is
/// observed again. When it is as it was observed before, and the metadata
/// of each file read is what it was before the read (#1278), the bytes
/// held are those of the snapshot. They are derived then, and stored
/// under that snapshot's pin whatever the KB does meanwhile: the index is
/// the derivation of the KB as it was at the second observation, which a
/// reader that finds the KB elsewhere reports as behind. A refresh that
/// derived while it read needed the KB to hold still for as long as it
/// derived; with files of 70,000 mentions being rewritten every second,
/// none ended, each threw seconds of work away, and the next began from
/// nothing.
///
/// When the read met an edit, it is done again ([`CATCH_UPS`] times): the
/// paths that differ between the two observations join the set, and
/// every path of the set is read again, so what is held is of one moment:
/// the last round read all of it between two observations that agree. A
/// round costs the read alone. Past the bound nothing is stored
/// ([`Outcome::Moved`]).
///
/// More than [`hold_at_most`] bytes of changed files are not held: such
/// a refresh derives as it reads, in one round, and stores only if the KB
/// held still meanwhile, as every refresh did before.
///
/// The lock is held for the rounds of the read, the derivation of what
/// changed and the commit. Meanwhile a command that wants to refresh
/// waits half a second and answers `index=behind`, and readers read.
fn write(
    tx: rusqlite::Transaction<'_>,
    (ws, repo, git): (&Workspace, &Repo, &GitExecutable<'_>),
    (old, now): (&Stored, &Snapshot),
    (paths, members): (&BTreeSet<String>, &BTreeSet<String>),
    probe: &dyn Fn(&str),
) -> Result<Outcome> {
    let late = |paths: &BTreeSet<String>| Ok(Outcome::Late(paths.len()));
    let (mut now, mut paths, mut members) = (now.clone(), paths.clone(), members.clone());
    let mut round = 0_usize;
    let count = loop {
        let seen = super::stat::take(&ws.root, &paths);
        let Some(fetched) = files::fetch(&tx, ws, (&paths, &members), probe)? else {
            return late(&paths);
        };
        probe("read");
        if super::wait::overdue() {
            return late(&paths);
        }
        // The files were read after the snapshot was observed. Derive
        // from them only if the snapshot still holds, so a reader that
        // reports this pin sees exactly its derivation (spec/KbRefresh.tla,
        // Recheck), and if no file was written and put back while it was
        // read (#1278).
        let after = super::observe(ws, repo, git)?;
        let moved =
            after.pin.digest != now.pin.digest || !super::stat::written(&ws.root, &seen).is_empty();
        match (derived(moved), fetched) {
            (Publish::Replace, Fetched::Streamed(count)) => break count,
            (Publish::Replace, Fetched::Held(held)) => match files::derive(&tx, held, probe)? {
                Some(count) => break count,
                None => return late(&paths),
            },
            (Publish::Keep | Publish::Retry, Fetched::Held(_)) if round < CATCH_UPS => {
                let between = Stored {
                    pin: now.pin.clone(),
                    dirty: now.dirty.iter().map(|(path, _)| path.clone()).collect(),
                };
                let Some(more) = changed(repo, git, &between, &after)? else {
                    return Ok(Outcome::Moved(old.pin.clone(), paths.len()));
                };
                paths.extend(more);
                members = listed(repo, git)?.into_iter().collect();
                now = after;
                round = round.saturating_add(1);
            }
            (Publish::Keep | Publish::Retry, _) => {
                return Ok(Outcome::Moved(old.pin.clone(), paths.len()));
            }
        }
    };
    // Before the pin is replaced: the count holds only for the pin it names.
    super::verify::refreshed(&tx, &now.pin.digest, count)?;
    for (key, value) in snapshot_meta(&now) {
        tx.prepare_cached("INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)")?
            .execute((&key, &value))?;
    }
    probe("derived");
    // The last look: a commit is not stopped half way.
    if super::wait::overdue() {
        return late(&paths);
    }
    match tx.commit() {
        Ok(()) => {
            bump_generation(&repo.git_dir);
            Ok(Outcome::Done(count, Box::new(now)))
        }
        Err(error) if is_busy(&error) => Ok(Outcome::Behind(old.pin.clone(), paths.len())),
        Err(error) => Err(error.into()),
    }
}

/// Increment `<git_dir>/writfold/kb-generation` (best-effort) so concurrent
/// readers (`RuleSnapshot::load`) detect writes/refreshes across reads (#1759).
fn bump_generation(git_dir: &std::path::Path) {
    let dir = git_dir.join("writfold");
    let path = dir.join("kb-generation");
    let cur = crate::files::text(&path)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(&path, format!("{}\n", cur.saturating_add(1)));
}

/// By how many files the index on `conn` is behind `now`; `None` when the
/// two cannot be compared. For a reader that refreshes nothing.
pub(super) fn behind_by(
    conn: &Connection,
    (ws, repo, git): (&Workspace, &Repo, &GitExecutable<'_>),
    old: &Stored,
    now: &Snapshot,
) -> Result<Option<usize>> {
    if old.pin.digest == now.pin.digest {
        return Ok(Some(0));
    }
    match to_read((repo, git), old, now, &BTreeSet::new())? {
        Some(read) => Ok(Some(files::count(conn, ws, (&read.0, &read.1))?)),
        None => Ok(None),
    }
}
