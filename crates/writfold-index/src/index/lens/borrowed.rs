//! A hook's view over a sibling work tree's index, in a work tree that has
//! none (#1357, `spec/KbSiblingView.tla`).
//!
//! The index is another work tree's of the same repository, of this KB's
//! root and of this build's schema and extractor
//! ([`super::super::sibling`]). The rows of an index depend on the paths
//! and bytes of the KB's files and on nothing else of a work tree, so
//! every file of this tree is read and compared with the digest the index
//! holds, and the view derives those that differ, the files that only one
//! side has included. No row is written to either index; opening the
//! sibling's rolls a dead writer's journal back, as any reader does.
//! Of `meta`, the view shows the pin and state of this tree and the
//! sibling's other keys, which no covered fact reads.
//!
//! In one read transaction on the sibling's file the hook reads the pin,
//! the rows it did not derive again and the pointer, and then makes the
//! view: it holds that state for as long as the rules read it, and a
//! file that is no longer the sibling's index when it is checked is not
//! decided from.
//!
//! The try has [`TIME`]. One that outlasts it is noted in this work
//! tree's Git directory, and the next try waits ([`super::backoff`]).
use super::super::compare::{self, Held};
use super::super::place::Place;
use super::super::sibling;
use super::super::{IndexState, Opened, listed, observe, refresh, stat, wait};
use super::{Probe, Tried, Unseen, backoff, read, views};
use crate::error::Result;
use crate::workspace::{Repo, Workspace};
use std::collections::BTreeSet;
use std::time::{Duration, Instant, SystemTime};
use writfold_runtime::git::GitExecutable;

/// What a hook has for a view over a sibling's index.
pub const TIME: Duration = Duration::from_secs(1);

/// One try for a view over a sibling's index at the observation `now`,
/// which has to end before `until`.
pub(super) fn once(
    ws: &Workspace,
    (repo, git): (&Repo, &GitExecutable<'_>),
    place: &Place,
    (bound, probe, until): (u64, Probe<'_>, Instant),
) -> Result<Tried> {
    // The reader threads have no hook's time of their own to ask.
    let until = wait::work_left().map_or(until, |left| until.min(Instant::now() + left));
    let none = Ok(Tried::No(Unseen::Unasked));
    let Some(from) = sibling::choose(place, &repo.git_dir, None) else {
        return none;
    };
    if backoff::waits(place.dir(), &from.name(), SystemTime::now()) {
        return Ok(Tried::No(Unseen::Tried));
    }
    let late = || Instant::now() >= until;
    let slow = || {
        backoff::failed(place.dir(), &from.name(), SystemTime::now());
        Ok(Tried::No(Unseen::Slow))
    };
    if late() {
        return slow();
    }
    let Some(conn) = from.read(wait::brief())? else {
        return none;
    };
    wait::reads_wait(&conn, ws.hook)?;
    let Some(base) = refresh::base(&conn)? else {
        return none;
    };
    let held: Held = compare::held(&conn)?;
    let paths = listed(repo, git)?;
    let seen = stat::take(&ws.root, &paths);
    let Some(differ) = compare::differing(&held, &ws.root, &paths, &late) else {
        return slow();
    };
    probe("compared")?;
    let members: BTreeSet<String> = paths.into_iter().collect();
    let mut apart = match read(&conn, ws, (&differ, &members), (bound, probe))? {
        Ok(apart) => apart,
        Err(why) => return Ok(Tried::No(why)),
    };
    probe("viewed")?;
    // The one look with Git, after the files were read: when no file was
    // written since before the reads and no path came or went, what was
    // read is the KB at the pin this look finds.
    let now = observe(ws, repo, git)?;
    let same = listed(repo, git)?.into_iter().collect::<BTreeSet<_>>() == members;
    if !same || !stat::written(&ws.root, &seen).is_empty() {
        return Ok(Tried::Again(now));
    }
    let rows = apart.derived()?;
    if late() {
        return slow();
    }
    conn.execute_batch("BEGIN")?;
    let kept = |mut rows: Held| {
        rows.retain(|path, _| !differ.contains(path));
        rows
    };
    // The pin, the rows the view shows of the stored ones, and the file.
    if !apart.holds(&conn, &base.pin.digest)?
        || kept(compare::held(&conn)?) != kept(held)
        || !from.still(place)
    {
        return Ok(Tried::Again(now));
    }
    // Inside the transaction: the view scans the sibling's rows too.
    views::put(&conn, &rows, &apart.gone, &now)?;
    backoff::succeeded(place.dir());
    Ok(Tried::View(Opened {
        conn,
        pin: now.pin,
        state: IndexState::Fresh,
        file: Some(from.file.clone()),
        taken: None,
    }))
}
