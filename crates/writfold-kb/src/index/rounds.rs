//! The rounds of one opening of the index (#1238, #1272).
//!
//! A round observes the KB, brings the stored index up to it and looks
//! again ([`super::open_probed`]). A command gives up after three rounds
//! that each met an edit and answers from the stored index, which says
//! that it is behind. A hook of the guard ([`wait::Whole`]) decides from
//! no index that is behind: it goes on, round after round, until its
//! time for work is over, and then it has no index to read
//! ([`KbError::FarBehind`], which says what kept the index behind). That
//! takes its rule's action.
use super::{IndexState, Opened, wait};
use crate::error::{KbError, KeptBehind, Result};
use std::time::Duration;

/// What one round gave.
pub(super) enum Round {
    Done(Box<Opened>),
    /// The KB moved meanwhile: observe again. After a refresh that lost,
    /// with the stored index as it is, to answer from when no round is
    /// left.
    Again(Option<Box<Opened>>),
}

/// Observations before a command gives up on a moving KB.
pub(super) const ATTEMPTS: usize = 3;

/// How long a hook of the guard leaves another process that is writing
/// the index before it looks again.
const AGAIN: Duration = Duration::from_millis(50);

/// By how many files the index is behind, when it says so.
fn behind_by(opened: &Opened) -> Option<usize> {
    if let IndexState::Behind(changed) = opened.state {
        Some(changed)
    } else {
        None
    }
}

/// Run rounds until one opens the index, or none is left. A round is
/// told whether it is the first: only that one may take what the command
/// has already seen of the KB (#1228), every later one observes again.
pub(super) fn go_on(round: &dyn Fn(bool) -> Result<Round>) -> Result<Opened> {
    let guard = wait::work_left().is_some();
    let mut behind = None;
    for done in 1_usize.. {
        match round(done == 1) {
            Ok(Round::Done(opened)) => match behind_by(&opened).filter(|_| guard) {
                Some(changed) => {
                    behind = Some((opened, changed, KeptBehind::Busy));
                    // Another process is writing the index: leave it time.
                    std::thread::sleep(AGAIN);
                }
                None => return Ok(*opened),
            },
            Ok(Round::Again(Some(stored))) => {
                let changed = behind_by(&stored).unwrap_or(0);
                behind = Some((stored, changed, KeptBehind::Moving));
            }
            Ok(Round::Again(None)) => {}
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
    match behind {
        Some((_, changed, kept)) if guard => Err(KbError::FarBehind { changed, kept }),
        // A refresh lost to edits of the KB: the stored index is the
        // derivation of the pin it names, and the answer says it is behind.
        Some((stored, _, _)) => Ok(*stored),
        None => Err(KbError::Refused(
            "the KB or its index kept changing while the index was opened; run the command again"
                .into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{ATTEMPTS, Round, go_on};
    use crate::error::{KbError, KeptBehind, Result};
    use crate::index::wait::Whole;
    use crate::index::{IndexState, Opened, unpinned};
    use std::cell::Cell;
    use std::time::Duration;

    fn opened(state: IndexState) -> Result<Box<Opened>> {
        Ok(Box::new(Opened {
            conn: rusqlite::Connection::open_in_memory()?,
            pin: unpinned(),
            state,
            file: None,
        }))
    }

    /// A command has three rounds, and then answers from the index that
    /// lost each of them.
    #[test]
    fn a_command_answers_behind_after_three_rounds() -> Result<()> {
        let rounds = Cell::new(0_usize);
        let firsts = Cell::new(0_usize);
        let lost = |first: bool| {
            rounds.set(rounds.get().saturating_add(1));
            firsts.set(firsts.get().saturating_add(usize::from(first)));
            Ok(Round::Again(Some(opened(IndexState::Behind(4))?)))
        };
        assert_eq!(go_on(&lost)?.state, IndexState::Behind(4));
        assert_eq!((rounds.get(), firsts.get()), (ATTEMPTS, 1));
        Ok(())
    }

    /// A hook of the guard goes on past three rounds and past an index
    /// that another process keeps behind, and takes the index that is up
    /// to date.
    #[test]
    fn a_guard_hook_goes_on_until_the_index_is_up_to_date() -> Result<()> {
        let _hook = Whole::begin(Some(Duration::from_secs(3600)));
        let rounds = Cell::new(0_usize);
        let round = |first: bool| {
            assert_eq!(
                first,
                rounds.get() == 0,
                "only the first round is the first"
            );
            rounds.set(rounds.get().saturating_add(1));
            Ok(match rounds.get() {
                1..=4 => Round::Again(Some(opened(IndexState::Behind(4))?)),
                5 | 6 => Round::Done(opened(IndexState::Behind(2))?),
                _ => Round::Done(opened(IndexState::Refreshed(2))?),
            })
        };
        assert_eq!(go_on(&round)?.state, IndexState::Refreshed(2));
        assert_eq!(rounds.get(), 7);
        Ok(())
    }

    /// When its time is over the hook has no index, and says what kept
    /// it behind: also when what ended the last round is a read of Git
    /// that the hook's time cut short. An error with no index behind it
    /// is the error.
    #[test]
    fn a_guard_hook_out_of_time_says_what_kept_the_index_behind() -> Result<()> {
        let far = |ended: Result<Opened>| match ended {
            Err(KbError::FarBehind { changed, kept }) => Ok((changed, kept)),
            Err(other) => Err(other),
            Ok(opened) => Err(KbError::Refused(format!("{:?}", opened.state))),
        };
        let cut_short = |_first: bool| Err(KbError::Refused("git: deadline elapsed".into()));
        for (first, kept) in [
            (IndexState::Behind(3), KeptBehind::Busy),
            (IndexState::Behind(3), KeptBehind::Moving),
        ] {
            let _hook = Whole::begin(Some(Duration::from_millis(120)));
            let rounds = Cell::new(0_usize);
            let round = |_first: bool| {
                rounds.set(rounds.get().saturating_add(1));
                match (rounds.get(), kept) {
                    (1, KeptBehind::Busy) => Ok(Round::Done(opened(first)?)),
                    (1, _) => Ok(Round::Again(Some(opened(first)?))),
                    _ => {
                        std::thread::sleep(Duration::from_millis(150));
                        cut_short(false)
                    }
                }
            };
            assert_eq!(far(go_on(&round))?, (3, kept));
            assert_eq!(rounds.get(), 2);
        }
        let _hook = Whole::begin(Some(Duration::ZERO));
        let said = go_on(&cut_short).err().map(|error| error.to_string());
        assert_eq!(said.as_deref(), Some("refused: git: deadline elapsed"));
        Ok(())
    }
}
