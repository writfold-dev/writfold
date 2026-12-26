//! The stored index as it is (#1654): for a screen, which refreshes
//! nothing and writes nothing. The connection is a hook's
//! ([`super::busy::peek`]), so another process's write keeps a read out
//! for half a second at the most.
use super::{IndexState, Opened, Snapshot, busy, observe, place::Place, refresh};
use crate::error::{KbError, Result};
use crate::workspace::{Repo, Workspace};
use writfold_runtime::git::GitExecutable;

/// `Ok(None)` when there is no index to read. A KB that the index is not
/// the derivation of is [`IndexState::Behind`] by the files that differ,
/// zero when they cannot be counted.
pub fn stored(ws: &Workspace, repo: &Repo, git: &GitExecutable<'_>) -> Result<Option<Opened>> {
    let Ok(place) = Place::of(repo) else {
        return Ok(None);
    };
    for _ in 0..super::place::RESOLVES {
        let Some(file) = place.current() else { break };
        let conn = match busy::peek(&file) {
            Ok(conn) => conn,
            // A rebuild replaced it between the pointer and the open.
            Err(_) if !file.exists() => continue,
            Err(error) => return Err(KbError::from(error)),
        };
        let Some(old) = refresh::base(&conn)? else {
            break;
        };
        let now: Snapshot = observe(ws, repo, git)?;
        let state = match refresh::behind_by(&conn, (ws, repo, git), &old, &now)? {
            Some(0) if old.pin.digest == now.pin.digest => IndexState::Fresh,
            Some(changed) => IndexState::Behind(changed),
            None => IndexState::Behind(0),
        };
        return Ok(Some(Opened {
            conn,
            pin: old.pin,
            state,
            file: Some(file),
            taken: None,
        }));
    }
    Ok(None)
}
