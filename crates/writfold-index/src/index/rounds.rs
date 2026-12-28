//! The rounds of one opening of the index (#1238, #1272).
//!
//! A round observes the KB, brings the stored index up to it and looks
//! again ([`super::open_probed`]). A command gives up after three rounds
//! that each met an edit and answers from the stored index, which says
//! that it is behind.
//!
//! A hook of the guard ([`wait::Whole`]) cannot say that, so it goes on,
//! round after round, until its time for work is over. What it decides
//! from is the KB **as it was at a moment after the call began**. On a
//! KB that many agents edit, the index is never at the hook's latest
//! look: another process holds the write lock, and by the time that one
//! commits the KB has moved on. So a stored index is taken in two cases
//! beside the plain one, a refresh of the hook's own:
//!
//! - **Its pin is one this hook observed itself** ([`looked`]): the index
//!   is the derivation of the KB as the hook saw it, at an earlier look
//!   of the same call.
//! - **The hook has seen its pin change twice in the same file**
//!   ([`Tally`]). A refresh takes the write lock before it reads, and
//!   stores only when the KB, observed again under that lock, is as it
//!   was observed before. The second of two writers took the lock after
//!   the first one's commit, which came after the hook's first read of
//!   the pin: so the KB was at the second pin at a moment after the hook
//!   began. One change is not enough: that writer may have observed
//!   before the hook began. A file that a build put in place starts the
//!   count again, since a build observes without that lock.
//!
//! An index that meets neither within the hook's time is no index to
//! decide from ([`KbError::FarBehind`], which says what kept it behind):
//! that takes the rule's action. The model is `spec/KbHookRead.tla`.
//!
//! A hook does not derive a change of more references than
//! `refresh::files::REFERENCES`, which would hold the write lock for
//! seconds and might not end in the hook's time. It takes the stored
//! index if one of the two cases holds, and else says at once that the
//! index is behind by more than a hook derives.
use super::{IndexState, Opened, wait};
use crate::error::{KbError, KeptBehind, Result};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::thread::ThreadId;
use std::time::Duration;

/// What one round gave.
pub(super) enum Round {
    Done(Box<Opened>),
    /// The KB moved meanwhile: observe again. After a refresh that lost,
    /// with the stored index as it is, to answer from when no round is
    /// left.
    Again(Option<Box<Opened>>),
    /// The stored index is behind by more than a hook of the guard
    /// derives ([`KeptBehind::Many`]): it is taken as it is or not at all.
    Many(Box<Opened>),
}

/// Observations before a command gives up on a moving KB.
pub(super) const ATTEMPTS: usize = 3;

/// How long a hook of the guard leaves another process that is writing
/// the index before it looks again.
const AGAIN: Duration = Duration::from_millis(50);

/// Changes of the pin in one file after which the pin is of a moment
/// after the hook began.
const CHANGES: usize = 2;

/// The pins that the guard's hook on each thread has observed of the KB
/// since it began, kept by thread as [`wait`] keeps the hook itself.
static LOOKS: Mutex<Vec<(ThreadId, String)>> = Mutex::new(Vec::new());

/// Note that this thread observed the KB at the pin `digest`. Nothing is
/// kept outside a hook of the guard: a command decides from its last
/// observation only.
pub(super) fn looked(digest: &str) {
    if wait::work_left().is_some() {
        let me = std::thread::current().id();
        let mut all = LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
        all.push((me, digest.to_owned()));
    }
}

/// Forget what this thread observed: its hook is over.
pub(super) fn forget() {
    let me = std::thread::current().id();
    let mut all = LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|(id, _)| *id != me);
}

fn looked_at(digest: &str) -> bool {
    let me = std::thread::current().id();
    let all = LOOKS.lock().unwrap_or_else(PoisonError::into_inner);
    all.iter().any(|(id, seen)| *id == me && seen == digest)
}

/// What a hook of the guard has seen of the stored index, round by round.
#[derive(Default)]
struct Tally {
    /// The file and the pin of the last round's read.
    last: Option<(Option<PathBuf>, String)>,
    /// How often the pin has changed in that file since the hook first
    /// read it.
    changes: usize,
}

impl Tally {
    /// Count this round's read of the stored index, and say whether the
    /// index may be decided from as it is.
    fn takes(&mut self, stored: &Opened) -> bool {
        let pin = &stored.pin.digest;
        self.changes = match &self.last {
            Some((file, last)) if *file == stored.file && last == pin => self.changes,
            Some((file, _)) if *file == stored.file => self.changes.saturating_add(1),
            Some(_) | None => 0,
        };
        self.last = Some((stored.file.clone(), pin.clone()));
        self.changes >= CHANGES || looked_at(pin)
    }
}

/// By how many files the index is behind, when it says so.
fn behind_by(opened: &Opened) -> Option<usize> {
    if let IndexState::Behind(changed) = opened.state {
        Some(changed)
    } else {
        None
    }
}

/// The stored index as one a hook of the guard decides from: it is the
/// derivation of the KB at a moment of this call.
fn taken(mut stored: Box<Opened>) -> Opened {
    stored.state = IndexState::Fresh;
    *stored
}

/// Run rounds until one opens the index, or none is left. A round is
/// told whether it is the first: only that one may take what the command
/// has already seen of the KB (#1228), every later one observes again.
pub(super) fn go_on(round: &dyn Fn(bool) -> Result<Round>) -> Result<Opened> {
    let guard = wait::work_left().is_some();
    let mut tally = Tally::default();
    let mut behind = None;
    let mut busy = None;
    for done in 1_usize.. {
        match round(done == 1) {
            Ok(Round::Done(opened)) => match behind_by(&opened).filter(|_| guard) {
                Some(_) if tally.takes(&opened) => return Ok(taken(opened)),
                Some(changed) => {
                    behind = Some((opened, changed, KeptBehind::Busy));
                    // Another process is writing the index: leave it time.
                    std::thread::sleep(AGAIN);
                }
                None => return Ok(*opened),
            },
            Ok(Round::Again(Some(stored))) if guard && tally.takes(&stored) => {
                return Ok(taken(stored));
            }
            Ok(Round::Again(Some(stored))) => {
                let changed = behind_by(&stored).unwrap_or(0);
                behind = Some((stored, changed, KeptBehind::Moving));
            }
            Ok(Round::Again(None)) => {}
            // Looking again would find the same change: the answer is now.
            Ok(Round::Many(stored)) if tally.takes(&stored) => return Ok(taken(stored)),
            Ok(Round::Many(stored)) => {
                let changed = behind_by(&stored).unwrap_or(0);
                let kept = KeptBehind::Many;
                return Err(KbError::FarBehind { changed, kept });
            }
            // A read that another process's write kept out for all the
            // hook had left to wait: its time is over, and busy is the
            // answer when no index was read before.
            Err(error @ KbError::Busy(_)) if guard => {
                busy = Some(error);
                std::thread::sleep(AGAIN);
            }
            // The hook's time ended a read of Git in this round: what it
            // has to say is that the index stayed behind.
            Err(_) if guard && behind.is_some() && wait::overdue() => break,
            Err(error) => return Err(error),
        }
        let over = if guard {
            wait::overdue()
        } else {
            done >= ATTEMPTS
        };
        if over {
            break;
        }
    }
    match (behind, busy) {
        (Some((_, changed, kept)), _) if guard => Err(KbError::FarBehind { changed, kept }),
        // A refresh lost to edits of the KB: the stored index is the
        // derivation of the pin it names, and the answer says it is behind.
        (Some((stored, _, _)), _) => Ok(*stored),
        (None, Some(busy)) => Err(busy),
        (None, None) => Err(KbError::Refused(
            "the KB or its index kept changing while the index was opened; run the command again"
                .into(),
        )),
    }
}

#[cfg(test)]
mod tests;
