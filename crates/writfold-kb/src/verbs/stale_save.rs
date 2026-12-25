//! Saving the verdicts of one `kb stale` for the readers that ask nothing.
//!
//! One transaction for all of them. A commit for each citation is four
//! fsyncs and an exclusive lock for each: on a KB with 1,300 citations that
//! was more than a minute of waiting for the disk, in which other processes
//! met a locked index.
use super::stale::detail;
use crate::error::Result;
use crate::index::busy::{BRIEF_WAIT, READ_WAIT, is_busy, moved};
use crate::session::Session;
use crate::stale::{Checked, Cite, Verdict};
use crate::time;
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior};

/// Save every verdict this run computed, all or none. The answer never
/// depends on it: when another process holds the index, or has moved it to
/// another snapshot since, nothing is saved and the note says so.
pub(super) fn save(
    session: &Session<'_>,
    (cites, checked): (&[Cite], &[Checked]),
    unkept: &dyn Fn(&str) -> bool,
) -> Result<Option<String>> {
    // A verdict read from a check receipt is never cached here: that would
    // stamp it with this machine's time and restart its lifetime.
    let ours: Vec<(&Cite, &Checked)> = (cites.iter().zip(checked))
        .filter(|(_, checked)| checked.recorded.is_none())
        .filter(|(cite, _)| !cite.kind.as_deref().is_some_and(unkept))
        .collect();
    if ours.is_empty() {
        return Ok(None);
    }
    // A write waits briefly: while it waits, new readers are kept out.
    session.conn.busy_timeout(BRIEF_WAIT)?;
    let written = write(session, &ours);
    session.conn.busy_timeout(READ_WAIT)?;
    let why = match written {
        Ok(true) => return Ok(None),
        Ok(false) => "the index moved to another snapshot meanwhile",
        Err(error) if is_busy(&error) => "another process is writing the index",
        // SQLite refuses a write to a file that left its path.
        Err(error) if moved(&error) => "a rebuild replaced the index meanwhile",
        Err(error) => return Err(error.into()),
    };
    Ok(Some(format!(
        "these verdicts were not saved: {why}; other commands show the earlier ones until `writfold kb stale` runs again"
    )))
}

/// `false`: the stored index is no longer the one the citations were read
/// from, so a place in it may now hold another token.
fn write(session: &Session<'_>, ours: &[(&Cite, &Checked)]) -> rusqlite::Result<bool> {
    let tx = Transaction::new_unchecked(&session.conn, TransactionBehavior::Immediate)?;
    // An index outside Git or as of a commit is this process's own.
    if session.file.is_some() {
        let pin: Option<String> = tx
            .query_row("SELECT value FROM meta WHERE key = 'pin'", [], |r| r.get(0))
            .optional()?;
        if pin.as_deref() != Some(session.pin.digest.as_str()) {
            return Ok(false);
        }
    }
    {
        let mut insert = tx.prepare_cached(
            "INSERT OR REPLACE INTO cite_checks VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?;
        let now = time::stamp(session.now);
        for (cite, checked) in ours {
            let (first, last, path) = match &checked.verdict {
                Verdict::Moved { path, first, last } => (Some(*first), Some(*last), path.clone()),
                Verdict::Renamed { to } => (None, None, Some(to.clone())),
                _ => (None, None, None),
            };
            insert.execute((
                &cite.path,
                &cite.ord,
                &checked.head,
                &checked.verdict.name(),
                &first,
                &last,
                &path,
                &detail(&checked.verdict),
                &now,
            ))?;
        }
    }
    tx.commit()?;
    Ok(true)
}
