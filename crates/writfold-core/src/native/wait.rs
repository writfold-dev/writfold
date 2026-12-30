//! Waiting on a set of owned handles, stopping an owned handle, and
//! continuing a resting child only after its last result was told (#1839,
//! `proofs/Calculus/Wait.lean`).
//!
//! Laws (each a theorem in `Calculus.Wait`, linked by `*_implements`):
//! - `only_owner_controls`: only the owner may wait for or stop a handle.
//! - `empty_needs_deadline`: `wait` on an empty set is refused without a deadline.
//! - `not_owner_refused`: naming any handle the caller does not own refuses the call.
//! - `ended_answers_at_once`: an already-ended untold owned handle answers immediately.
//! - `ended_is_member_untold`: `Ended(id)` names an owned `EndedUntold` target in the set.
//! - `nothing_to_wait_for_iff`: a non-empty all-owned set answers `NothingToWaitFor` iff every target is `Told`.
//! - `due_needs_deadline`: `Due` is returned only when a deadline was given and passed.
//! - `may_continue_requires_told`: a `mail` continues a resting child only after its result was told.

/// Lifecycle stage of a waited-for handle (#1839).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    /// Still working.
    Live,
    /// Ended, result not yet told to its owner.
    EndedUntold,
    /// Already told (resting or closed with no untold result).
    Told,
}

/// One handle named in a `wait` call.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Target {
    pub id: u64,
    pub owner: u64,
    pub stage: Stage,
}

/// Why a `wait` call is refused before waiting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// Empty handle set requires a `seconds` deadline.
    EmptyWithoutDeadline,
    /// At least one named handle is not owned by the caller.
    NotOwner,
}

/// What `wait(handles, deadline)` answers (#1839).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Answer {
    /// One handle of the set has ended and was not yet told.
    Ended(u64),
    /// The deadline passed before any handle ended.
    Due,
    /// Something arrived in the caller's own queue.
    Woken,
    /// No handle in the non-empty set is live or untold.
    NothingToWaitFor,
    /// Keep waiting for a live handle or deadline.
    Waiting,
    /// Refused before waiting.
    Refused(Refusal),
}

/// Whether `actor` owns the handle owned by `owner`: only the owner may wait
/// for or stop it.
pub fn may_control(actor: u64, owner: u64) -> bool {
    actor == owner
}

/// Whether a `mail` call from the owner's response to request `mail_from_req`
/// may continue a resting child whose last result was told at `told_at_req`.
pub fn may_continue(told_at_req: Option<u64>, mail_from_req: u64) -> bool {
    match told_at_req {
        Some(told) => mail_from_req >= told,
        None => false,
    }
}

/// Decide what `wait(targets, has_deadline)` answers for `actor`, given
/// whether the deadline is `due` and whether the caller was `woken` by
/// incoming mail or steer.
pub fn decide(
    actor: u64,
    targets: &[Target],
    has_deadline: bool,
    due: bool,
    woken: bool,
) -> Answer {
    if targets.is_empty() {
        if !has_deadline {
            return Answer::Refused(Refusal::EmptyWithoutDeadline);
        }
        if woken {
            return Answer::Woken;
        }
        if due {
            return Answer::Due;
        }
        return Answer::Waiting;
    }
    let mut all_owned = true;
    let mut first_ended: Option<u64> = None;
    let mut any_live = false;
    let mut i = 0;
    while i < targets.len() {
        let target = targets[i];
        if !may_control(actor, target.owner) {
            all_owned = false;
        }
        match target.stage {
            Stage::EndedUntold => {
                if first_ended.is_none() {
                    first_ended = Some(target.id);
                }
            }
            Stage::Live => {
                any_live = true;
            }
            Stage::Told => {}
        }
        i += 1;
    }
    if !all_owned {
        Answer::Refused(Refusal::NotOwner)
    } else if let Some(id) = first_ended {
        Answer::Ended(id)
    } else if !any_live {
        Answer::NothingToWaitFor
    } else if woken {
        Answer::Woken
    } else if has_deadline && due {
        Answer::Due
    } else {
        Answer::Waiting
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: u64, owner: u64, stage: Stage) -> Target {
        Target { id, owner, stage }
    }

    #[test]
    fn empty_set_requires_deadline() {
        assert_eq!(
            decide(0, &[], false, false, false),
            Answer::Refused(Refusal::EmptyWithoutDeadline)
        );
        assert_eq!(decide(0, &[], true, false, false), Answer::Waiting);
        assert_eq!(decide(0, &[], true, true, false), Answer::Due);
        assert_eq!(decide(0, &[], true, false, true), Answer::Woken);
    }

    #[test]
    fn not_owner_is_refused() {
        assert_eq!(
            decide(
                0,
                &[t(1, 0, Stage::Live), t(2, 1, Stage::EndedUntold)],
                false,
                false,
                false
            ),
            Answer::Refused(Refusal::NotOwner)
        );
        assert!(may_control(0, 0));
        assert!(!may_control(0, 1));
    }

    #[test]
    fn ended_untold_answers_at_once_and_told_answers_nothing_to_wait_for() {
        assert_eq!(
            decide(
                0,
                &[t(1, 0, Stage::Live), t(2, 0, Stage::EndedUntold)],
                true,
                true,
                true
            ),
            Answer::Ended(2)
        );
        assert_eq!(
            decide(
                0,
                &[t(1, 0, Stage::Told), t(2, 0, Stage::Told)],
                true,
                true,
                true
            ),
            Answer::NothingToWaitFor
        );
        assert_eq!(
            decide(0, &[t(1, 0, Stage::Live)], true, true, false),
            Answer::Due
        );
        assert_eq!(
            decide(0, &[t(1, 0, Stage::Live)], false, true, false),
            Answer::Waiting
        );
        assert_eq!(
            decide(0, &[t(1, 0, Stage::Live)], false, false, true),
            Answer::Woken
        );
    }

    #[test]
    fn may_continue_requires_told_at_or_before_mail_request() {
        assert!(!may_continue(None, 5));
        assert!(!may_continue(Some(4), 3));
        assert!(may_continue(Some(4), 4));
        assert!(may_continue(Some(4), 5));
    }
}
