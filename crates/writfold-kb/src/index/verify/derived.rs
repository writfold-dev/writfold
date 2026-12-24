//! `index check` (#1209): the live index against a derivation of every
//! file with nothing tokenized. The rows are built by the code a rebuild
//! uses, into a scratch database whose `fts` and `tri` are ordinary tables,
//! and compared as a rebuild is. It says nothing about the entries of
//! `tri`, and it repairs nothing.
use super::{Report, fulltext, generation, tables};
use crate::error::Result;
use crate::index::{Snapshot, build, inputs, listed, observe, snapshot_meta, sweep, temporary};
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
/// that it moved. `meanwhile` runs once the copy is taken (tests write
/// there).
pub fn against_files(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    file: &Path,
    snapshot: &Snapshot,
    meanwhile: &dyn Fn(),
) -> Result<Report> {
    sweep(file);
    let index = super::super::connect(file)?;
    index.execute_batch("BEGIN DEFERRED")?;
    let taken = (|| -> Result<Option<Connection>> {
        // The first read takes the lock the copy is made under.
        if generation(&index)?.0 != snapshot.pin.digest {
            return Ok(None);
        }
        fulltext::copy_of(&index, &temporary(file, "copy")).map(Some)
    })();
    index.execute_batch("COMMIT")?;
    let compared = match taken? {
        None => None,
        Some(copy) => {
            meanwhile();
            let files = inputs(&ws.root, listed(repo, git)?);
            let aside = temporary(file, "check");
            Some(compare(&copy, files, &snapshot_meta(snapshot), &aside)?)
        }
    };
    let moved = observe(ws, repo, git)?.pin.digest != snapshot.pin.digest;
    Ok(match compared {
        Some(report) if !moved => report,
        Some(_) | None => Report {
            moved: true,
            ..Report::default()
        },
    })
}
