use super::{ATTEMPTS, Round, go_on, looked};
use crate::error::{KbError, KeptBehind, Result};
use crate::index::Pin;
use crate::index::wait::Whole;
use crate::index::{IndexState, Opened, unpinned};
use std::cell::Cell;
use std::path::PathBuf;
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

/// A stored index as a round finds it behind: in `file`, at `pin`.
fn stored(file: &str, pin: &str) -> Result<Box<Opened>> {
    let mut found = opened(IndexState::Behind(1))?;
    found.file = Some(PathBuf::from(file));
    found.pin = Pin {
        head: None,
        dirty: 0,
        digest: pin.to_owned(),
    };
    Ok(found)
}

/// What a guard hook with time ends with, given the stored index each
/// round finds behind: the pin it decides from and the round it took.
fn decided(rounds: &[(&str, &str)]) -> Result<(String, usize)> {
    let _hook = Whole::begin(Some(Duration::from_secs(3600)));
    let at = Cell::new(0_usize);
    let round = |_first: bool| {
        let (file, pin) = rounds.get(at.get()).copied().unwrap_or(("f", "end"));
        at.set(at.get().saturating_add(1));
        match rounds.len() < at.get() {
            // Past the list: an index that is up to date.
            true => Ok(Round::Done(opened(IndexState::Refreshed(9))?)),
            false if at.get().is_multiple_of(2) => Ok(Round::Done(stored(file, pin)?)),
            false => Ok(Round::Again(Some(stored(file, pin)?))),
        }
    };
    let taken = go_on(&round)?;
    let pin = match taken.state {
        IndexState::Fresh => taken.pin.digest,
        other => format!("{other:?}"),
    };
    Ok((pin, at.get()))
}

/// The pin of another process's second commit since the hook's first
/// read is of a moment after the hook began: it is decided from, as an
/// index that is up to date. One commit is not enough, and neither is
/// the same pin read again.
#[test]
fn a_pin_that_changed_twice_in_one_file_is_decided_from() -> Result<()> {
    let twice = [("f", "x"), ("f", "y"), ("f", "z")];
    assert_eq!(decided(&twice)?, ("z".to_owned(), 3));
    // X, Y, X: two commits, though the pin is the first one's again.
    let back = [("f", "x"), ("f", "x"), ("f", "y"), ("f", "y"), ("f", "x")];
    assert_eq!(decided(&back)?, ("x".to_owned(), 5));
    let once = [("f", "x"), ("f", "y"), ("f", "y"), ("f", "y")];
    assert_eq!(decided(&once)?, ("Refreshed(9)".to_owned(), 5));
    Ok(())
}

/// A file that a build put in place starts the count again: a build
/// observes outside the write lock, so its pin may be of a moment before
/// the hook began.
#[test]
fn a_replaced_file_starts_the_count_again() -> Result<()> {
    let replaced = [("f", "x"), ("f", "y"), ("g", "z"), ("g", "w")];
    assert_eq!(decided(&replaced)?, ("Refreshed(9)".to_owned(), 5));
    let then_twice = [("f", "x"), ("f", "y"), ("g", "z"), ("g", "w"), ("g", "v")];
    assert_eq!(decided(&then_twice)?, ("v".to_owned(), 5));
    Ok(())
}

/// An index at a pin the hook observed itself is decided from at once;
/// what a hook observed is forgotten with the hook, and a command keeps
/// no such list.
#[test]
fn a_pin_the_hook_observed_itself_is_decided_from() -> Result<()> {
    looked("before");
    {
        let _hook = Whole::begin(Some(Duration::from_secs(3600)));
        looked("mine");
        assert_eq!(decided(&[("f", "mine")])?, ("mine".to_owned(), 1));
        assert_eq!(decided(&[("f", "before")])?.1, 2);
    }
    assert_eq!(decided(&[("f", "mine")])?, ("Refreshed(9)".to_owned(), 2));
    Ok(())
}

/// A read that meets another process's write in a later round is a
/// reason to look again, not the hook's answer: earlier rounds have used
/// the hook's wait, so that read did not wait. When the time is over
/// with nothing but that, busy is what the hook says. A read that is
/// busy in the first round has waited, and is the answer (#1270).
#[test]
fn a_busy_read_in_a_later_round_is_a_reason_to_look_again() -> Result<()> {
    let busy = || Err(KbError::Busy(Duration::ZERO));
    let rounds = Cell::new(0_usize);
    let round = |_first: bool| {
        rounds.set(rounds.get().saturating_add(1));
        match rounds.get() {
            1 => Ok(Round::Again(None)),
            2 | 3 => busy(),
            _ => Ok(Round::Done(opened(IndexState::Fresh)?)),
        }
    };
    {
        let _hook = Whole::begin(Some(Duration::from_secs(3600)));
        assert_eq!(go_on(&round)?.state, IndexState::Fresh);
        assert_eq!(rounds.get(), 4);
        rounds.set(0);
        assert!(matches!(go_on(&|_| busy()), Err(KbError::Busy(_))));
    }
    // A command says busy at once, in whichever round.
    rounds.set(0);
    assert!(matches!(go_on(&round), Err(KbError::Busy(_))));
    assert_eq!(rounds.get(), 2);
    let _hook = Whole::begin(Some(Duration::from_millis(120)));
    rounds.set(0);
    let ever_busy = |_first: bool| {
        rounds.set(rounds.get().saturating_add(1));
        match rounds.get() {
            1 => Ok(Round::Again(None)),
            _ => busy(),
        }
    };
    assert!(matches!(go_on(&ever_busy), Err(KbError::Busy(_))));
    assert!(rounds.get() > 2, "{}", rounds.get());
    Ok(())
}
