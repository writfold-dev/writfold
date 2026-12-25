//! A hook's view over a sibling work tree's index, in a work tree that has
//! none (#1357, `spec/KbSiblingView.tla`).
//!
//! The index is another work tree's of the same repository, of this KB's
//! root and of this build's schema and extractor
//! ([`super::super::sibling`]). The rows of an index depend on the paths
//! and bytes of the KB's files and on nothing else of a work tree, so
//! every file of this tree is read and compared with the digest the index
//! holds, and the view derives those that differ, the files that only one
//! side has included. Nothing is written to either index.
//!
//! In one read transaction on the sibling's file the hook reads the pin
//! and the rows it did not derive again, and the pointer: a file that is
//! no longer the sibling's index is not decided from.
//!
//! The try has [`TIME`]. One that outlasts it leaves a note in this work
//! tree's Git directory that names the sibling's file, and no later hook
//! tries that file again; a command that builds or takes over an index
//! here removes the note ([`super::super::place`]).
use super::super::compare::{self, Held};
use super::super::place::{Place, SLOW_VIEW};
use super::super::sibling::{self, Sibling};
use super::super::{IndexState, Opened, listed, observe, refresh, stat, wait};
use super::{Probe, Tried, Unseen, read, views};
use crate::error::Result;
use crate::workspace::{Repo, Workspace};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use writfold_runtime::git::GitExecutable;

/// What a hook has for a view over a sibling's index.
pub const TIME: Duration = Duration::from_secs(1);

/// Note that the file `sibling` took too long here. A note that cannot be
/// written costs the next hook one more try.
fn note(place: &Place, sibling: &Sibling) {
    let dir = place.dir();
    let _ = std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(dir.join(SLOW_VIEW), sibling.name()));
}

/// Whether this sibling's file was noted as too slow.
fn noted(place: &Place, sibling: &Sibling) -> bool {
    std::fs::read(place.dir().join(SLOW_VIEW)).is_ok_and(|held| held == sibling.name().as_bytes())
}

/// One try for a view over a sibling's index at the observation `now`,
/// which has to end before `until`.
pub(super) fn once(
    ws: &Workspace,
    (repo, git): (&Repo, &GitExecutable<'_>),
    place: &Place,
    (bound, probe, until): (u64, Probe<'_>, Instant),
) -> Result<Tried> {
    let none = Ok(Tried::No(Unseen::Unasked));
    let Some(from) = sibling::choose(place, &repo.git_dir, None) else {
        return none;
    };
    if noted(place, &from) {
        return Ok(Tried::No(Unseen::Tried));
    }
    let late = || Instant::now() >= until || wait::overdue();
    let slow = || {
        note(place, &from);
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
    views::put(&conn, &apart.derived()?, &apart.gone, &now)?;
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
    Ok(Tried::View(Opened {
        conn,
        pin: now.pin,
        state: IndexState::Fresh,
        file: Some(from.file.clone()),
        taken: None,
    }))
}
