//! The files a refresh reads, and their derivation in its transaction.
use super::super::build::{Input, delete_file, digest, insert_file};
use super::super::{derive as rows, input};
use super::graph::graph;
use crate::error::Result;
use crate::workspace::Workspace;
use rusqlite::OptionalExtension;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many bytes of changed files a refresh holds before it derives:
/// 64 MiB. A larger change is derived as it is read.
static HELD: AtomicUsize = AtomicUsize::new(64 * 1024 * 1024);

/// Set how many bytes of changed files a refresh holds before it derives.
/// A test sets none, and every refresh of its process derives as it reads.
pub fn hold_at_most(bytes: usize) {
    HELD.store(bytes, Ordering::Relaxed);
}

/// A path whose bytes are not the ones the index has, with its input as
/// it is now; `None` when it is no input any more.
pub(super) type Differing = (String, Option<Input>);

/// What the read of a refresh ended with.
pub(super) enum Fetched {
    /// The changed files, held in memory and not yet derived.
    Held(Vec<Differing>),
    /// They were more than a refresh holds: derived as they were read.
    /// The number derived.
    Streamed(usize),
}

/// `path` as it is now, when the index does not have exactly that.
fn differing(
    tx: &rusqlite::Transaction<'_>,
    ws: &Workspace,
    members: &BTreeSet<String>,
    path: &str,
) -> Result<Option<Option<Input>>> {
    let fresh = members
        .contains(path)
        .then(|| input(&ws.root, path.to_owned()))
        .flatten();
    let prior: Option<Vec<u8>> = tx
        .prepare_cached("SELECT sha256 FROM files WHERE path = ?1")?
        .query_row([path], |r| r.get(0))
        .optional()?;
    let unchanged = match (&fresh, &prior) {
        (None, None) => true,
        (Some(i), Some(d)) => i.bytes.is_ok() && digest(&i.bytes) == *d,
        _ => false,
    };
    Ok((!unchanged).then_some(fresh))
}

/// Read each of `paths` and keep those whose bytes are not the ones the
/// index has. Past what a refresh holds, derive what was kept and go on
/// deriving each as it is read. `None` when a hook's time ended, and the
/// caller drops the transaction.
pub(super) fn fetch(
    tx: &rusqlite::Transaction<'_>,
    ws: &Workspace,
    (paths, members): (&BTreeSet<String>, &BTreeSet<String>),
    probe: &dyn Fn(&str),
) -> Result<Option<Fetched>> {
    let limit = HELD.load(Ordering::Relaxed);
    let mut held: Vec<Differing> = Vec::new();
    let mut bytes = 0_usize;
    let mut streamed: Option<Marks> = None;
    for path in paths {
        probe("file");
        if super::super::wait::overdue() {
            return Ok(None);
        }
        let Some(fresh) = differing(tx, ws, members, path)? else {
            continue;
        };
        if let Some(marks) = &mut streamed {
            marks.derive(tx, path, fresh)?;
            continue;
        }
        let size = fresh.as_ref().and_then(|i| i.bytes.as_ref().ok());
        bytes = bytes.saturating_add(size.map_or(0, Vec::len));
        held.push((path.clone(), fresh));
        if bytes > limit {
            let mut marks = Marks::default();
            for (path, fresh) in held.drain(..) {
                marks.derive(tx, &path, fresh)?;
            }
            streamed = Some(marks);
        }
    }
    match streamed {
        Some(marks) => Ok(Some(Fetched::Streamed(marks.graph(tx)?))),
        None => Ok(Some(Fetched::Held(held))),
    }
}

/// Derive the files that were read and held, then the graph. The number
/// derived; `None` when a hook's time ended.
pub(super) fn derive(
    tx: &rusqlite::Transaction<'_>,
    held: Vec<Differing>,
    probe: &dyn Fn(&str),
) -> Result<Option<usize>> {
    let mut marks = Marks::default();
    for (path, fresh) in held {
        probe("derive");
        // Dropping the transaction undoes what was derived so far.
        if super::super::wait::overdue() {
            return Ok(None);
        }
        marks.derive(tx, &path, fresh)?;
    }
    marks.graph(tx).map(Some)
}

/// The files a refresh has derived, and whether the references and the
/// key inputs of each changed.
#[derive(Default)]
struct Marks {
    rederived: Vec<String>,
    changed: Vec<bool>,
    keyed: Vec<bool>,
}

impl Marks {
    /// Replace the Phase A rows of `path` by those of `fresh`.
    fn derive(
        &mut self,
        tx: &rusqlite::Transaction<'_>,
        path: &str,
        fresh: Option<Input>,
    ) -> Result<()> {
        let before = raws(tx, path)?;
        let refs_before = rows::refs_digest(tx, path)?;
        let keys_before = rows::key_inputs_digest(tx, path)?;
        delete_file(tx, path)?;
        match fresh {
            Some(fresh) => insert_file(tx, fresh)?,
            None => super::super::refs::replace(tx, path, &[])?,
        }
        forget_verdicts(tx, path, &before)?;
        self.changed
            .push(rows::refs_digest(tx, path)? != refs_before);
        self.keyed
            .push(rows::key_inputs_digest(tx, path)? != keys_before);
        self.rederived.push(path.to_owned());
        Ok(())
    }

    /// Phase B over what was derived; the number of files derived.
    fn graph(self, tx: &rusqlite::Transaction<'_>) -> Result<usize> {
        let count = self.rederived.len();
        if count > 0 {
            graph(tx, count, (&self.rederived, &self.changed), &self.keyed)?;
        }
        Ok(count)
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
