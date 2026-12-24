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
/// `index`, then check `index`'s `fts` on a copy at `shape`. The caller's
/// read transaction, if any, is the one state compared.
pub fn compare(
    index: &Connection,
    files: impl IntoIterator<Item = build::Input>,
    meta: &[(&str, String)],
    aside: &Path,
    shape: &Path,
) -> Result<Report> {
    let mut derived = fulltext::scratch(aside)?;
    build::build(&mut derived, files, meta, false)?;
    let mut report = Report {
        tables: tables(index, &derived)?,
        ..Report::default()
    };
    drop(derived);
    report.integrity = fulltext::checked(index, &fulltext::scratch(shape)?, "fts", false)?;
    Ok(report)
}

/// [`compare`] for the live index at `file`, inside one read transaction
/// at the snapshot's pin. When the KB is no longer at that pin, before or
/// after, the report only says that it moved. `after_derive` runs once the
/// comparison has ended (tests edit the KB there).
pub fn against_files(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    file: &Path,
    snapshot: &Snapshot,
    after_derive: &dyn Fn(),
) -> Result<Report> {
    sweep(file);
    let index = super::super::connect(file)?;
    index.execute_batch("BEGIN DEFERRED")?;
    let compared = (|| -> Result<Option<Report>> {
        if generation(&index)?.0 != snapshot.pin.digest {
            return Ok(None);
        }
        let files = inputs(&ws.root, listed(repo, git)?);
        let (aside, shape) = (temporary(file, "check"), temporary(file, "shape"));
        compare(&index, files, &snapshot_meta(snapshot), &aside, &shape).map(Some)
    })();
    index.execute_batch("COMMIT")?;
    after_derive();
    let moved = observe(ws, repo, git)?.pin.digest != snapshot.pin.digest;
    Ok(match compared? {
        Some(report) if !moved => report,
        Some(_) | None => Report {
            moved: true,
            ..Report::default()
        },
    })
}
