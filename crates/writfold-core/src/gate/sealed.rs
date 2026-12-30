//! Sealed gate integrity, local caught-share weak-gate floor, retry
//! disclosure, and held-out visibility (#1889).
//!
//! - Any modification of a sealed check during work voids a passing outcome
//!   (`seal_verdict`, `sealed_pass`).
//! - Local (touched-region) caught share is classified honestly as a
//!   weak-gate floor (`catch_floor`): `< 25%` (`4 * caught < planted`) flags
//!   `WeakFloor`, while `AboveFloor` never claims all bugs are ruled out.
//! - Prior failed attempts are disclosed beside every pass (`retry_note`).
//! - Held-out checks hide check body/details from non-operators
//!   (`show_details`).

use crate::gate::Outcome;

/// Integrity verdict for sealed check files pinned before work begins.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SealVerdict {
    /// Every sealed check matches its pre-work digest.
    Intact,
    /// At least one sealed check was modified, added, or removed during work.
    Voided,
    /// No checks were sealed for this run/goal.
    Unsealed,
}

/// Honest classification of local (touched-region) caught share of planted
/// mistakes (#1889): a weak-gate floor, never a proof of absence of bugs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatchFloor {
    /// No planted mistakes were measured (or invalid `caught > planted`).
    Unmeasured,
    /// Caught share strictly below 25% (`4 * caught < planted`): weak gate.
    WeakFloor,
    /// Caught share at least 25%: clears the weak-gate floor (does not rule
    /// out structural/ordering bugs).
    AboveFloor,
}

/// Retry-count disclosure beside a gate verdict (#1889).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RetryNote {
    /// Passed on the first attempt (no prior failures).
    Clean,
    /// Passed after `0` prior failed attempts.
    AfterFailures(u32),
    /// Check did not pass.
    NotPassed,
}

/// Verify that all `sealed_count` sealed checks remained intact.
/// `sealed_count == 0` is `Unsealed`; any count mismatch or modified file
/// is `Voided`.
pub fn seal_verdict(sealed_count: usize, intact: &[bool]) -> SealVerdict {
    if sealed_count == 0 {
        return SealVerdict::Unsealed;
    }
    if intact.len() != sealed_count {
        return SealVerdict::Voided;
    }
    let mut i = 0;
    while i < intact.len() {
        if !intact[i] {
            return SealVerdict::Voided;
        }
        i += 1;
    }
    SealVerdict::Intact
}

/// Apply seal integrity to a gate outcome: editing any sealed check during
/// work voids a `Pass` to `Unknown` (never passing); failures stay `Fail`.
pub fn sealed_pass(outcome: Outcome, seal: SealVerdict) -> Outcome {
    match seal {
        SealVerdict::Voided => match outcome {
            Outcome::Pass => Outcome::Unknown,
            Outcome::Fail => Outcome::Fail,
            Outcome::Unknown => Outcome::Unknown,
        },
        SealVerdict::Intact | SealVerdict::Unsealed => outcome,
    }
}

/// Classify local caught share against the 25% weak-gate floor without
/// overflow: `4 * caught < planted` iff `caught < planted / 4` or
/// (`planted % 4 > 0` and `caught == planted / 4`).
pub fn catch_floor(caught: u32, planted: u32) -> CatchFloor {
    if planted == 0 || caught > planted {
        return CatchFloor::Unmeasured;
    }
    let q = planted / 4;
    let r = planted % 4;
    if caught < q || (r > 0 && caught == q) {
        CatchFloor::WeakFloor
    } else {
        CatchFloor::AboveFloor
    }
}

/// Retry disclosure beside a gate result: discloses prior failure count on
/// every pass that followed at least one failed attempt.
pub fn retry_note(passed: bool, prior_failures: u32) -> RetryNote {
    if !passed {
        return RetryNote::NotPassed;
    }
    if prior_failures == 0 {
        RetryNote::Clean
    } else {
        RetryNote::AfterFailures(prior_failures)
    }
}

/// Held-out checks reveal body/details only to the operator; non-operators
/// see only the pass/fail verdict.
pub fn show_details(held_out: bool, is_operator: bool) -> bool {
    !held_out || is_operator
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_voids_pass_when_modified() {
        assert_eq!(seal_verdict(0, &[]), SealVerdict::Unsealed);
        assert_eq!(seal_verdict(2, &[true, true]), SealVerdict::Intact);
        assert_eq!(seal_verdict(2, &[true, false]), SealVerdict::Voided);
        assert_eq!(seal_verdict(2, &[true]), SealVerdict::Voided);

        assert_eq!(
            sealed_pass(Outcome::Pass, SealVerdict::Voided),
            Outcome::Unknown
        );
        assert_eq!(
            sealed_pass(Outcome::Fail, SealVerdict::Voided),
            Outcome::Fail
        );
        assert_eq!(
            sealed_pass(Outcome::Pass, SealVerdict::Intact),
            Outcome::Pass
        );
    }

    #[test]
    fn catch_floor_exact_quarter_boundary() {
        assert_eq!(catch_floor(0, 0), CatchFloor::Unmeasured);
        assert_eq!(catch_floor(5, 4), CatchFloor::Unmeasured);
        assert_eq!(catch_floor(0, 1), CatchFloor::WeakFloor);
        assert_eq!(catch_floor(1, 1), CatchFloor::AboveFloor);
        assert_eq!(catch_floor(0, 4), CatchFloor::WeakFloor);
        assert_eq!(catch_floor(1, 4), CatchFloor::AboveFloor);
        assert_eq!(catch_floor(1, 5), CatchFloor::WeakFloor);
        assert_eq!(catch_floor(2, 5), CatchFloor::AboveFloor);
        assert_eq!(catch_floor(2, 12), CatchFloor::WeakFloor);
        assert_eq!(catch_floor(3, 12), CatchFloor::AboveFloor);
    }

    #[test]
    fn retry_and_held_out() {
        assert_eq!(retry_note(false, 3), RetryNote::NotPassed);
        assert_eq!(retry_note(true, 0), RetryNote::Clean);
        assert_eq!(retry_note(true, 4), RetryNote::AfterFailures(4));

        assert!(show_details(false, false));
        assert!(!show_details(true, false));
        assert!(show_details(true, true));
    }
}
