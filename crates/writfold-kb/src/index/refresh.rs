//! Incremental refresh, keyed by the Git commit and the dirty set.
//!
//! The changed paths are those `diff-tree` reports between the stored and
//! the current HEAD, plus the union of the stored and current dirty sets.
//! Each is re-read; one whose digest still equals its `files` row is left
//! alone. The rest have their Phase A rows replaced (or removed, when the
//! path is no longer an input), then Phase B is recomputed in full, all in
//! one `BEGIN IMMEDIATE` transaction that also moves the stored snapshot.
//!
//! Readers go on reading while that transaction derives (#1246): it keeps the
//! pages it changed in memory ([`WRITE_CACHE_KIB`]) and writes the file
//! only in its commit. With SQLite's default cache of 2 MiB, a changed
//! file of some megabytes filled the cache at once; each time, SQLite
//! synced the journal and wrote pages into the database file, and from
//! the first such write the refresher held the exclusive lock until its
//! commit: readers were shut out for the whole refresh, and the refresh
//! made a hundred syncs where it needs four.
use super::build::{delete_file, digest, insert_file};
use super::busy::is_busy;
use super::wait::write_waits;
use super::{Pin, Snapshot, derive, input, listed, snapshot_meta};
use crate::error::Result;
use crate::layout::classify;
use crate::workspace::{CANCELLED, Repo, Workspace, budgets};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use std::collections::{BTreeMap, BTreeSet};
use writfold_core::graph::{Plan, affected, plan};
use writfold_core::publish::{Publish, derived};
use writfold_runtime::git::{GitExecutable, kb_diff_tree};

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
    /// Refreshed; the number of files re-derived.
    Done(usize),
    /// The write lock was busy: the stored pin and the changed-path count.
    Behind(Pin, usize),
    /// The stored head is unknown here (or there is none): rebuild.
    Rebuild,
    /// A KB file changed while the refresh read it: nothing was stored;
    /// observe again. The stored pin and the changed-path count, for an
    /// answer from the index as it is when no round is left (#1238).
    Moved(Pin, usize),
}

/// The snapshot an index was derived at, from its `meta` rows.
struct Stored {
    pin: Pin,
    dirty: Vec<String>,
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
/// with `read` when the changed files are read and the KB is not yet
/// observed again (a test puts a file back there), and with `derived`
/// when every change is made and nothing is committed yet (a test reads
/// the index there, as another process would).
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
fn to_read(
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

/// The write of a refresh, in the transaction `tx`: derive the changed
/// paths, recompute the graph, and commit if the snapshot still holds.
fn write(
    tx: rusqlite::Transaction<'_>,
    (ws, repo, git): (&Workspace, &Repo, &GitExecutable<'_>),
    (old, now): (&Stored, &Snapshot),
    (paths, members): (&BTreeSet<String>, &BTreeSet<String>),
    probe: &dyn Fn(&str),
) -> Result<Outcome> {
    let seen = super::stat::take(&ws.root, paths);
    let mut rederived: Vec<String> = Vec::new();
    let mut changed: Vec<bool> = Vec::new();
    let mut keyed: Vec<bool> = Vec::new();
    let mut count = 0;
    for path in paths {
        let fresh = members
            .contains(path)
            .then(|| input(&ws.root, path.clone()))
            .flatten();
        let prior: Option<(Vec<u8>, String)> = tx
            .prepare_cached("SELECT sha256, parse_status FROM files WHERE path = ?1")?
            .query_row([path], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let unchanged = match (&fresh, &prior) {
            (None, None) => true,
            (Some(i), Some((d, _))) => i.bytes.is_ok() && digest(&i.bytes) == *d,
            _ => false,
        };
        if unchanged {
            continue;
        }
        let before = raws(&tx, path)?;
        let refs_before = derive::refs_digest(&tx, path)?;
        let keys_before = derive::key_inputs_digest(&tx, path)?;
        delete_file(&tx, path)?;
        match fresh {
            Some(fresh) => insert_file(&tx, fresh)?,
            None => super::refs::replace(&tx, path, &[])?,
        }
        forget_verdicts(&tx, path, &before)?;
        changed.push(derive::refs_digest(&tx, path)? != refs_before);
        keyed.push(derive::key_inputs_digest(&tx, path)? != keys_before);
        rederived.push(path.clone());
        count += 1;
    }
    if count > 0 {
        graph(&tx, count, (&rederived, &changed), &keyed)?;
    }
    probe("read");
    // The files were read after the snapshot was observed. Store the
    // derivation only if the snapshot still holds, so a reader that reports
    // this pin sees exactly its derivation (spec/KbWrite.tla, RecheckPin),
    // and if no file was written and put back while it was read (#1278).
    let moved = super::observe(ws, repo, git)?.pin.digest != now.pin.digest
        || !super::stat::written(&ws.root, &seen).is_empty();
    if !matches!(derived(moved), Publish::Replace) {
        return Ok(Outcome::Moved(old.pin.clone(), paths.len()));
    }
    // Before the pin is replaced: the count holds only for the pin it names.
    super::verify::refreshed(&tx, &now.pin.digest, count)?;
    for (key, value) in snapshot_meta(now) {
        tx.prepare_cached("INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)")?
            .execute((&key, &value))?;
    }
    probe("derived");
    match tx.commit() {
        Ok(()) => Ok(Outcome::Done(count)),
        Err(error) if is_busy(&error) => Ok(Outcome::Behind(old.pin.clone(), paths.len())),
        Err(error) => Err(error.into()),
    }
}

/// Citation token texts of a file, by ordinal.
fn raws(tx: &rusqlite::Transaction<'_>, path: &str) -> Result<BTreeMap<u32, String>> {
    let mut statement = tx.prepare_cached("SELECT ord, raw FROM citations WHERE path = ?1")?;
    let found = statement
        .query_map([path], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
    Ok(found)
}

/// Drop cached verdicts of a re-derived file whose token at the same
/// ordinal changed, as a rebuild would.
fn forget_verdicts(
    tx: &rusqlite::Transaction<'_>,
    path: &str,
    before: &BTreeMap<u32, String>,
) -> Result<()> {
    let after = raws(tx, path)?;
    let mut statement = tx.prepare_cached("SELECT ord FROM cite_checks WHERE path = ?1")?;
    let cached = statement
        .query_map([path], |r| r.get::<_, u32>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for ord in cached {
        if before.get(&ord).is_none() || before.get(&ord) != after.get(&ord) {
            tx.prepare_cached("DELETE FROM cite_checks WHERE path = ?1 AND ord = ?2")?
                .execute((path, ord))?;
        }
    }
    Ok(())
}

/// Phase B after a refresh re-derived `count` files: the keys, then the
/// edges of the [`affected`] files as [`plan`] decides; the work done is
/// kept in `meta` for `index status` (#59, #65).
fn graph(
    tx: &rusqlite::Transaction<'_>,
    count: usize,
    (rederived, changed): (&[String], &[bool]),
    keyed: &[bool],
) -> Result<()> {
    // The keys are a function of the files' key inputs: when none moved,
    // they and every token's resolution are unchanged.
    let (dups, tokens) = if writfold_core::graph::any(keyed) {
        derive::keys_before(tx)?;
        derive::keys(tx)?;
        derive::moved(tx)?
    } else {
        Default::default()
    };
    let refs: BTreeSet<&String> = (rederived.iter().zip(changed))
        .filter(|(_, c)| **c)
        .map(|(p, _)| p)
        .collect();
    let files: BTreeSet<&String> = refs.iter().copied().chain(&dups).chain(&tokens).collect();
    let files: Vec<&String> = files.into_iter().collect();
    let marks: Vec<bool> = files
        .iter()
        .map(|p| affected(refs.contains(p), dups.contains(*p), tokens.contains(*p)))
        .collect();
    let (word, (deleted, written)) = match plan(&marks) {
        Plan::Skip => ("skip", (0, 0)),
        Plan::Delta => {
            let chosen: Vec<String> = (files.iter().zip(&marks))
                .filter(|(_, a)| **a)
                .map(|(p, _)| (*p).clone())
                .collect();
            ("delta", derive::of(tx, &chosen)?)
        }
    };
    let note = format!(
        "files={count} keys={} graph={word} affected={} edges-deleted={deleted} edges-written={written}",
        if writfold_core::graph::any(keyed) {
            "moved"
        } else {
            "same"
        },
        marks.iter().filter(|a| **a).count()
    );
    tx.prepare_cached("INSERT OR REPLACE INTO meta(key, value) VALUES ('last_refresh', ?1)")?
        .execute([note])?;
    Ok(())
}
