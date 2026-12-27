//! The index equals a rebuild: every derived table, selected in primary-key
//! order, compared row by row with a rebuild from the same snapshot, plus
//! the two full-text indexes ([`fulltext`]). Each table's
//! canonical digest is SHA-256 over its rows' typed values. Both sides are
//! streamed: two ordered cursors, one row each at a time (#58).
pub mod derived;
pub mod fulltext;
pub mod probes;

use super::place::Place;
use super::schema::{CANONICAL, TRI_AT, TRI_EQUAL, TRI_SINCE};
use super::{Snapshot, build_file, inputs, listed, lock};
use crate::error::{KbError, Result};
use crate::hex::hex;
use crate::workspace::{Repo, Workspace};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::path::Path;
use writfold_core::publish::{Publish, Repair, repair};
use writfold_runtime::git::GitExecutable;

/// One row: its key (the first columns, as text) and its encoded values.
struct Line {
    key: String,
    bytes: Vec<u8>,
}

/// One derived table in both indexes.
#[derive(Clone, Debug)]
pub struct Table {
    pub name: &'static str,
    pub rows: usize,
    pub digest: String,
    pub rebuilt_digest: String,
    /// The key of the first row that differs, if any.
    pub difference: Option<String>,
}

/// The comparison of an index with a rebuild.
#[derive(Clone, Debug, Default)]
pub struct VerifyReport {
    pub tables: Vec<Table>,
    /// What FTS5's `integrity-check` said of the live `fts`, if it failed.
    pub integrity: Option<String>,
    /// What SQLite's checks of pages, and of each of its indexes against
    /// its table, found ([`super::sound`]).
    pub damage: Option<String>,
    /// The live `tri` index against the rebuild's.
    pub trigram: fulltext::Trigram,
    /// Texts searched plainly and asked of `tri`.
    pub probes: probes::Probes,
    /// The rebuild replaced the index.
    pub replaced: bool,
    /// The KB or the live index moved during the comparison: nothing was
    /// replaced, and the comparison says nothing about the index.
    pub moved: bool,
}

impl VerifyReport {
    /// `<table> <key>` of the first difference, or what a full-text check
    /// found.
    pub fn first_difference(&self) -> Option<String> {
        self.tables
            .iter()
            .find_map(|t| t.difference.as_ref().map(|key| format!("{} {key}", t.name)))
            .or_else(|| self.integrity.as_ref().map(|e| format!("fts: {e}")))
            .or_else(|| self.damage.clone())
            .or_else(|| {
                let difference = self.trigram.difference.as_ref();
                difference.map(|d| format!("tri index {d}"))
            })
            .or_else(|| {
                let difference = self.probes.difference.as_ref();
                difference.map(|d| format!("substring probe {d}"))
            })
    }
}

fn encode(value: ValueRef<'_>, out: &mut Vec<u8>) {
    let (tag, bytes): (u8, Vec<u8>) = match value {
        ValueRef::Null => (0, Vec::new()),
        ValueRef::Integer(n) => (1, n.to_be_bytes().to_vec()),
        ValueRef::Real(x) => (2, x.to_bits().to_be_bytes().to_vec()),
        ValueRef::Text(t) => (3, t.to_vec()),
        ValueRef::Blob(b) => (4, b.to_vec()),
    };
    out.push(tag);
    out.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
    out.extend_from_slice(&bytes);
}

fn text(value: ValueRef<'_>) -> String {
    match value {
        ValueRef::Null => "null".into(),
        ValueRef::Integer(n) => n.to_string(),
        ValueRef::Real(x) => x.to_string(),
        ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned(),
        ValueRef::Blob(b) => hex(b),
    }
}

/// One row of an ordered select, encoded; `None` past the last.
fn line(row: Option<&rusqlite::Row<'_>>, columns: usize, keys: usize) -> Result<Option<Line>> {
    let Some(row) = row else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    let mut key = Vec::new();
    for index in 0..columns {
        let value = row.get_ref(index)?;
        encode(value, &mut bytes);
        if index < keys {
            key.push(text(value));
        }
    }
    Ok(Some(Line {
        key: key.join(" "),
        bytes,
    }))
}

/// One table in both indexes, two ordered cursors stepped together and
/// hashed as they go: one row of each in memory at a time. The first
/// difference is positional, as before: the smaller key of the first
/// differing pair, else the first row past the shorter side.
fn table(
    index: &Connection,
    rebuilt: &Connection,
    (name, select, keys): (&'static str, &str, usize),
) -> Result<Table> {
    let (mut ours, mut theirs) = (index.prepare(select)?, rebuilt.prepare(select)?);
    let columns = ours.column_count();
    let (mut a, mut b) = (ours.query([])?, theirs.query([])?);
    let (mut hash_a, mut hash_b) = (Sha256::new(), Sha256::new());
    let (mut rows, mut difference) = (0usize, None);
    loop {
        let left = line(a.next()?, columns, keys)?;
        let right = line(b.next()?, columns, keys)?;
        let first = match (&left, &right) {
            (None, None) => break,
            (Some(x), Some(y)) if x.bytes != y.bytes => Some(std::cmp::min(&x.key, &y.key).clone()),
            (Some(_), Some(_)) => None,
            (Some(x), None) => Some(x.key.clone()),
            (None, Some(y)) => Some(y.key.clone()),
        };
        if let Some(x) = &left {
            rows += 1;
            hash_a.update(&x.bytes);
        }
        if let Some(y) = &right {
            hash_b.update(&y.bytes);
        }
        difference = difference.or(first);
    }
    Ok(Table {
        name,
        rows,
        digest: hex(&hash_a.finalize()),
        rebuilt_digest: hex(&hash_b.finalize()),
        difference,
    })
}

/// Every derived table of `index` against that of `other`.
fn tables(index: &Connection, other: &Connection) -> Result<Vec<Table>> {
    let each = CANONICAL.into_iter();
    each.map(|spec| table(index, other, spec)).collect()
}

/// Compare the derived tables of `index` with those of `rebuilt`, and the
/// full-text indexes. `index` is a copy of the live index, or a private one:
/// the `integrity-check` of each writes to it.
pub fn compare(index: &Connection, rebuilt: &Connection) -> Result<VerifyReport> {
    let mut report = VerifyReport {
        tables: tables(index, rebuilt)?,
        ..VerifyReport::default()
    };
    report.integrity = fulltext::checked(index, "fts")?;
    report.damage = damage(index)?;
    report.trigram = fulltext::trigram(index, rebuilt)?;
    report.probes = probes::run(index)?;
    Ok(report)
}

/// `Some` when a page of `index`'s file, or an index of SQLite against its
/// table, is not sound: what a rebuild compares does not read every index.
fn damage(index: &Connection) -> Result<Option<String>> {
    Ok(match super::sound::sound(index) {
        Ok(true) => None,
        Ok(false) => Some("sqlite-integrity: a page, or an index against its table".into()),
        Err(KbError::Sqlite(error)) if super::busy::unusable(&error) => Some(error.to_string()),
        Err(error) => return Err(error),
    })
}

/// The live index's generation: its pin and SQLite's data version, which
/// changes when another connection commits.
fn generation(conn: &Connection) -> Result<(String, i64)> {
    let pin = conn.query_row("SELECT value FROM meta WHERE key = 'pin'", [], |r| r.get(0))?;
    let version = conn.query_row("PRAGMA data_version", [], |r| r.get(0))?;
    Ok((pin, version))
}

/// Take the write lock a repair is made under; `false` when another
/// writer keeps it past the wait, and then nothing is replaced.
fn lock_for_repair(index: &Connection) -> Result<bool> {
    match index.execute_batch("BEGIN IMMEDIATE") {
        Ok(()) => Ok(true),
        Err(error) if super::busy::is_busy(&error) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// The build lock for a verify whose caller does not hold it, and a
/// sweep under it.
fn builder(place: &Place, held: Option<&lock::Held>) -> Result<Option<lock::Held>> {
    if held.is_some() {
        return Ok(None);
    }
    let taken = match super::building(place, "verify", &|| false)? {
        super::Building::Go(held) => held,
        super::Building::Ready => None,
    };
    if taken.is_some() {
        place.sweep();
    }
    Ok(taken)
}

/// Note that a verify found the index equal at `pin`: what `index check`
/// says of the trigram entries. A write only when the note would change,
/// and only if the index is still the one compared. It is no part of the
/// comparison: a busy index, or one replaced meanwhile (which SQLite
/// refuses to write), is left with its older note.
fn confirmed(index: &Connection, compared: &(String, i64), label: &str) -> Result<()> {
    let notes = [(TRI_EQUAL, label), (TRI_SINCE, "0"), (TRI_AT, &compared.0)];
    let mut said = true;
    for (key, value) in notes {
        said &= note(index, key)?.as_deref() == Some(value);
    }
    if said {
        return Ok(());
    }
    index.busy_timeout(super::busy::BRIEF_WAIT)?;
    let written = (|| -> Result<()> {
        index.execute_batch("BEGIN IMMEDIATE")?;
        if generation(index)? == *compared {
            for (key, value) in notes {
                index.execute(
                    "INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)",
                    (key, value),
                )?;
            }
        }
        Ok(index.execute_batch("COMMIT")?)
    })();
    if written.is_err() && !index.is_autocommit() {
        index.execute_batch("ROLLBACK")?;
    }
    Ok(())
}

/// Carry the count of re-derived files over a refresh to the pin `now`,
/// inside its transaction and before the stored pin is replaced. A count
/// that does not hold for the stored pin was passed by a refresh that does
/// not count, an older version's, and is removed.
pub fn refreshed(index: &Connection, now: &str, count: usize) -> Result<()> {
    let counted = note(index, TRI_AT)?;
    if counted.is_none() || counted != note(index, "pin")? {
        index.execute("DELETE FROM meta WHERE key = ?1", [TRI_SINCE])?;
        return Ok(());
    }
    let add = "UPDATE meta SET value = CAST(value AS INTEGER) + ?1 WHERE key = ?2";
    index.prepare_cached(add)?.execute((count, TRI_SINCE))?;
    let at = "UPDATE meta SET value = ?1 WHERE key = ?2";
    index.prepare_cached(at)?.execute((now, TRI_AT))?;
    Ok(())
}

/// Whether the KB is no longer at `snapshot`, or a file was written and
/// put back while the build read it (#1278), which no observation shows.
fn source_moved(
    (ws, repo, git): (&Workspace, &Repo, &GitExecutable<'_>),
    snapshot: &Snapshot,
    seen: &super::stat::Taken,
) -> Result<bool> {
    let moved = super::observe(ws, repo, git)?.pin.digest != snapshot.pin.digest;
    Ok(moved || !super::stat::written(&ws.root, seen).is_empty())
}

/// A `meta` value.
pub fn note(index: &Connection, key: &str) -> Result<Option<String>> {
    let found = index.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0));
    Ok(found.optional()?)
}

/// Copy the live index, which must be at the snapshot's pin, and compare
/// the copy with a rebuild of the snapshot in a temporary file beside
/// `file`. The live index is read-locked for the copy only, so other
/// processes refresh it while the rebuild is made and compared. On a
/// mismatch the rebuild replaces the index only as
/// [`writfold_core::publish::repair`] decides: the KB still at the pin and
/// the live index still the generation copied, which is the file the
/// pointer names, both confirmed under the write lock (spec/KbRepair.tla).
/// The build lock is `held` or taken here: a verify builds, so it is one
/// of the builders ([`lock`]). `meanwhile` runs once the copy is taken and
/// `after_build` once it is compared, before anything is re-checked (tests
/// interleave a second writer there).
pub fn against_rebuild(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    (file, held): (&Path, Option<&lock::Held>),
    snapshot: &Snapshot,
    (meanwhile, after_build): (&dyn Fn(), &dyn Fn()),
) -> Result<VerifyReport> {
    let place = Place::of(repo)?;
    super::space::sort_beside(place.dir());
    let between = (meanwhile, after_build);
    let report = repaired(ws, repo, git, (&place, file, held), snapshot, between);
    super::space::named(report, place.dir())
}

/// [`against_rebuild`] in the index's place.
fn repaired(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    (place, file, held): (&Place, &Path, Option<&lock::Held>),
    snapshot: &Snapshot,
    (meanwhile, after_build): (&dyn Fn(), &dyn Fn()),
) -> Result<VerifyReport> {
    let taken_here = builder(place, held)?;
    let void = || VerifyReport {
        moved: true,
        ..VerifyReport::default()
    };
    // A rebuild has replaced the index this session opened: there is
    // nothing of this session's to compare.
    if place.current().as_deref() != Some(file) {
        return Ok(void());
    }
    let temporary = place.temporary("verify");
    let _partial = super::partial::Partial(&temporary);
    // Its own connection: the repair's write lock ends with it, whatever
    // the caller's connection holds, and SQLite's data version is per
    // connection, which is what the generation check needs.
    let index = &match super::connect(file) {
        Ok(index) => index,
        Err(_) if !file.exists() => return Ok(void()),
        Err(error) => return Err(error),
    };
    index.execute_batch("BEGIN DEFERRED")?;
    let taken = (|| -> Result<Option<(Connection, (String, i64))>> {
        // The first read takes the lock the copy is made under.
        let live = generation(index)?;
        if live.0 != snapshot.pin.digest {
            return Ok(None);
        }
        let copy = fulltext::copy_of(index, &place.temporary("copy"))?;
        Ok(Some((copy, live)))
    })();
    index.execute_batch("COMMIT")?;
    let compared = match taken? {
        None => None,
        Some((copy, live)) => {
            meanwhile();
            let paths = listed(repo, git)?;
            let seen = super::stat::take(&ws.root, &paths);
            build_file(&temporary, inputs(&ws.root, paths), snapshot)?;
            let report = compare(&copy, &Connection::open(&temporary)?)?;
            Some((report, live, seen))
        }
    };
    after_build();
    let Some((mut report, live, seen)) = compared else {
        return Ok(void());
    };
    let mismatch = report.first_difference().is_some();
    let source_moved = source_moved((ws, repo, git), snapshot, &seen)?;
    let mut locked = false;
    let live_moved = match mismatch {
        false => false,
        true => {
            locked = lock_for_repair(index)?;
            // The write lock of a file says nothing about the pointer: a
            // rebuild may have put a newer index in place meanwhile.
            !locked || generation(index)? != live || place.current().as_deref() != Some(file)
        }
    };
    let found = Repair {
        mismatch,
        source_moved,
        live_moved,
    };
    let done = match repair(&found) {
        // `locked` holds here: a repair is decided on a mismatch only, and
        // a mismatch takes the write lock above (#1221).
        Publish::Replace => place.put_held(file, &temporary).map(|put| match put {
            Some(_) => report.replaced = true,
            None => report.moved = true,
        }),
        Publish::Keep => {
            if !mismatch && !source_moved {
                confirmed(index, &live, &snapshot.pin.label())?;
            }
            std::fs::remove_file(&temporary).map_err(Into::into)
        }
        Publish::Retry => {
            report.moved = true;
            std::fs::remove_file(&temporary).map_err(Into::into)
        }
    };
    if locked {
        index.execute_batch("ROLLBACK")?;
    }
    done?;
    drop(taken_here);
    Ok(report)
}
