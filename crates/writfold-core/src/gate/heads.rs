//! Causal-head gate judgment (#1818): heads are found on the whole series
//! (`crate::order::heads`), then judged against the present bytes and age;
//! among current heads the one that withholds most decides
//! (`Calculus.Union.nothing_hidden`, `only_pass_grants`), an aged head on
//! the present bytes never yields `Satisfied`, and an unread receipt of the
//! gate prevents `Satisfied`.

use super::{Evidence, Outcome, State, current, newest_bound};
use crate::order::deciding;
use alloc::vec::Vec;

/// How much a receipt outcome withholds (`Calculus.Union.Out.rank`):
/// 0 grants (`Pass`), 1 (`Unknown`), 2 (`Fail`).
pub fn outcome_rank(outcome: Outcome) -> u8 {
    match outcome {
        Outcome::Pass => 0,
        Outcome::Unknown => 1,
        Outcome::Fail => 2,
    }
}

/// First head about the present bytes that is no longer current (aged past
/// TTL or premise moved), so an aged failing/passing head on the same bytes
/// is never hidden by a concurrent fresh pass.
pub fn aged_head(receipts: &[Evidence], heads: &[bool], same_bytes: &[bool]) -> Option<usize> {
    let mut i = 0;
    while i < receipts.len() && i < heads.len() && i < same_bytes.len() {
        if heads[i] && same_bytes[i] && !current(&receipts[i]) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Gate state from its receipts and their causal `heads` (#1818):
/// - Find the most-withholding current head via [`deciding`].
/// - A `Fail` head always yields `Failed`; an `Unknown` head yields `Unknown`.
/// - A `Pass` head yields `Stale` if another head on the present bytes aged
///   (`same_bytes[i] && !current`), `Unknown` if `any_unread`, else `Satisfied`.
/// - When no head is current, fall back to `newest_bound` (`Stale` or `Open`).
pub fn state_heads(
    receipts: &[Evidence],
    heads: &[bool],
    same_bytes: &[bool],
    any_unread: bool,
) -> (State, Option<usize>) {
    let mut stands = Vec::new();
    let mut ranks = Vec::new();
    let mut i = 0;
    while i < receipts.len() {
        stands.push(current(&receipts[i]));
        ranks.push(outcome_rank(receipts[i].outcome));
        i += 1;
    }
    match deciding(heads, &stands, &ranks) {
        Some(at) => match receipts[at].outcome {
            Outcome::Fail => (State::Failed, Some(at)),
            Outcome::Unknown => (State::Unknown, Some(at)),
            Outcome::Pass => match aged_head(receipts, heads, same_bytes) {
                Some(stale_at) => (State::Stale, Some(stale_at)),
                None => {
                    if any_unread {
                        (State::Unknown, Some(at))
                    } else {
                        (State::Satisfied, Some(at))
                    }
                }
            },
        },
        None => match newest_bound(receipts) {
            None => (State::Open, None),
            Some(newest) => (State::Stale, Some(newest)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(outcome: Outcome, current_flag: bool) -> Evidence {
        Evidence {
            outcome,
            same_definition: current_flag,
            same_scope: current_flag,
            bound: true,
        }
    }

    #[test]
    fn fail_head_beats_pass_head_and_aged_head_stays_stale() {
        // Concurrent fail + pass heads -> Failed, regardless of order.
        let r1 = [ev(Outcome::Fail, true), ev(Outcome::Pass, true)];
        assert_eq!(
            state_heads(&r1, &[true, true], &[true, true], false),
            (State::Failed, Some(0))
        );
        let r2 = [ev(Outcome::Pass, true), ev(Outcome::Fail, true)];
        assert_eq!(
            state_heads(&r2, &[true, true], &[true, true], false),
            (State::Failed, Some(1))
        );
        // Pass answered by aged Fail -> Stale (never brings back the pass).
        let r3 = [ev(Outcome::Pass, true), ev(Outcome::Fail, false)];
        assert_eq!(
            state_heads(&r3, &[false, true], &[true, true], false),
            (State::Stale, Some(1))
        );
        // Concurrent fresh Pass + aged Fail on same bytes -> Stale.
        assert_eq!(
            state_heads(&r3, &[true, true], &[true, true], false),
            (State::Stale, Some(1))
        );
        // Unread receipt file prevents Satisfied, preserves Open and Failed.
        let p = [ev(Outcome::Pass, true)];
        assert_eq!(
            state_heads(&p, &[true], &[true], true),
            (State::Unknown, Some(0))
        );
        assert_eq!(state_heads(&[], &[], &[], true), (State::Open, None));
        assert_eq!(
            state_heads(&r1, &[true, true], &[true, true], true),
            (State::Failed, Some(0))
        );
    }
}
