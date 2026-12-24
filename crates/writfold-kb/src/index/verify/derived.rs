//! `index check` (#1209): the live index against a derivation of every
//! file with nothing tokenized. The rows are built by the code a rebuild
//! uses, into a scratch database whose `fts` and `tri` are ordinary tables,
//! and compared as a rebuild is. It says nothing about the entries of
//! `tri`, and it repairs nothing.
use super::{Report, fulltext, generation, tables};
use crate::error::Result;
use crate::index::place::Place;
use crate::index::{Snapshot, build, inputs, listed, observe, snapshot_meta};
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
) -> Result<Report> {
    let mut derived = fulltext::scratch(aside)?;
    build::build(&mut derived, files, meta, false)?;
    let mut report = Report {
        tables: tables(index, &derived)?,
        ..Report::default()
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
) -> Result<Report> {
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
) -> Result<Report> {
    let void = || Report {
        moved: true,
        ..Report::default()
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
    let compared = match taken? {
        None => None,
        Some(copy) => {
            meanwhile();
            let files = inputs(&ws.root, listed(repo, git)?);
            let aside = place.scratch("check");
            Some(compare(&copy, files, &snapshot_meta(snapshot), &aside)?)
        }
    };
    // The index that was copied is the one compared: a rebuild that
    // replaced it meanwhile makes the comparison void.
    let moved = observe(ws, repo, git)?.pin.digest != snapshot.pin.digest
        || place.current().as_deref() != Some(file);
    Ok(match compared {
        Some(report) if !moved => report,
        Some(_) | None => void(),
    })
}
