//! The stored index as it is (#1654): for a screen, which refreshes
//! nothing and writes nothing. The connection is a hook's
//! ([`super::busy::peek`]), so another process's write keeps a read out
//! for half a second at the most.
use super::{IndexState, Opened, Snapshot, busy, observe, place::Place, refresh};
use crate::error::{KbError, Result};
use crate::workspace::{Repo, Workspace};
use std::sync::{Mutex, PoisonError};
use writfold_runtime::git::GitExecutable;

/// The count one opening of a screen made: counting the files behind takes
/// longer than all else here on a large KB (about 100 ms at 100,000 files),
/// so it is made once for an index and kept while that index is read.
#[derive(Debug, Default)]
pub struct Counted(Mutex<Option<(String, usize)>>);

impl Counted {
    fn of(&self, index: &str) -> Option<usize> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        (kept.as_ref()).and_then(|(pin, changed)| (pin == index).then_some(*changed))
    }

    fn keep(&self, index: &str, changed: usize) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *kept = Some((index.to_owned(), changed));
    }
}

/// `Ok(None)` when there is no index to read. A KB that the index is not
/// the derivation of is [`IndexState::Behind`] by the files that differ,
/// zero when they cannot be counted. With `counted`, a count already made
/// for this index is the one said.
pub fn stored(
    ws: &Workspace,
    repo: &Repo,
    git: &GitExecutable<'_>,
    counted: Option<&Counted>,
) -> Result<Option<Opened>> {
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
        let moved = old.pin.digest != now.pin.digest;
        let kept = counted
            .filter(|_| moved)
            .and_then(|c| c.of(&old.pin.digest));
        let state = match kept {
            Some(changed) => IndexState::Behind(changed),
            None => match refresh::behind_by(&conn, (ws, repo, git), &old, &now)? {
                Some(0) if !moved => IndexState::Fresh,
                Some(changed) => IndexState::Behind(changed),
                None => IndexState::Behind(0),
            },
        };
        if let (Some(counted), IndexState::Behind(changed)) = (counted, state) {
            counted.keep(&old.pin.digest, changed);
        }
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
