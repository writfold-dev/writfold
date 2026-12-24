//! `index check` (#1209): the live index against a derivation of every
//! file with nothing tokenized. The rows are built by the code a rebuild
//! uses, into a scratch database whose `fts` and `tri` are ordinary tables,
//! and compared as a rebuild is. It says nothing about the entries of
//! `tri`, and it repairs nothing.
use super::{VerifyReport, fulltext, generation, tables};
use crate::error::Result;
use crate::index::place::Place;
use crate::index::{Snapshot, build, inputs, listed, snapshot_meta};
use crate::workspace::{Repo, Workspace};
use rusqlite::Connection;
use std::path::Path;
use writfold_runtime::git::GitExecutable;

/// Derive `files` into a scratch database at `aside` and compare it with
/// `index`, a copy of the live index or a private one: `fts`'s check
/// writes to it.
pub fn compare(
    index: &Connection,
    files: impl IntoIterator<Item = build::Input>,
    meta: &[(&str, String)],
    aside: &Path,
) -> Result<VerifyReport> {
    let mut derived = fulltext::scratch(aside)?;
    build::build(&mut derived, files, meta, false)?;
    let mut report = VerifyReport {
        tables: tables(index, &derived)?,
        ..VerifyReport::default()
    };
    report.integrity = fulltext::checked(index, "fts")?;
    Ok(report)
}

/// [`compare`] for a copy of the live index at `file`, which must be at the
/// snapshot's pin; the live index is read-locked for the copy only. When
/// the KB is no longer at that pin, before or after, the report only says
/// that it moved; so it does when a rebuild put another index in place of
/// `file`, before the copy or after it (#1226). `meanwhile` runs once the
/// copy is taken (tests write there).
///
/// A check builds no index and holds no build lock, so it never waits for
/// a build and sweeps nothing. Its files have names a builder's sweep
/// leaves alone ([`Place::scratch`]) and are unlinked as soon as they are
/// open.
pub fn against_files(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    file: &Path,
    snapshot: &Snapshot,
    meanwhile: &dyn Fn(),
) -> Result<VerifyReport> {
    let place = Place::of(repo)?;
    super::super::space::sort_beside(place.dir());
    let report = in_place(ws, repo, git, (&place, file), snapshot, meanwhile);
    super::super::space::named(report, place.dir())
}

/// [`against_files`] in the index's place.
fn in_place(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    (place, file): (&Place, &Path),
    snapshot: &Snapshot,
    meanwhile: &dyn Fn(),
) -> Result<VerifyReport> {
    let void = || VerifyReport {
        moved: true,
        ..VerifyReport::default()
    };
    if place.current().as_deref() != Some(file) {
        return Ok(void());
    }
    // A rebuild unlinked the file between the pointer's read and here.
    let index = match super::super::connect(file) {
        Ok(index) => index,
        Err(_) if !file.exists() => return Ok(void()),
        Err(error) => return Err(error),
    };
    index.execute_batch("BEGIN DEFERRED")?;
    let taken = (|| -> Result<Option<Connection>> {
        // The first read takes the lock the copy is made under.
        if generation(&index)?.0 != snapshot.pin.digest {
            return Ok(None);
        }
        fulltext::copy_of(&index, &place.scratch("copy")).map(Some)
    })();
    index.execute_batch("COMMIT")?;
    let Some(copy) = taken? else {
        return Ok(void());
    };
    let paths = listed(repo, git)?;
    let seen = super::super::stat::take(&ws.root, &paths);
    meanwhile();
    let aside = place.scratch("check");
    let files = inputs(&ws.root, paths);
    let report = compare(&copy, files, &snapshot_meta(snapshot), &aside)?;
    // The index that was copied is the one compared: a rebuild that
    // replaced it meanwhile makes the comparison void. So does a KB that
    // moved, and a file written while it was read (#1278), which would
    // show as a difference the index does not have.
    let moved = super::source_moved((ws, repo, git), snapshot, &seen)?
        || place.current().as_deref() != Some(file);
    Ok(if moved { void() } else { report })
}
