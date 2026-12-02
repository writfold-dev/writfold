//! Lifecycle invariants a team declares (#297, `Calculus.Invariant`): a
//! user's lifecycle is finite, so "no path from a to b", "a final state
//! can be reached from a" and "every path from a to b visits z" are
//! decided by a search over the written changes (law T's `Along`). The
//! states are the numbers `0..n`; the changes are the pairs `from[e] ->
//! to[e]`, each one of the table's written edges between two states. The
//! search is the rounds of the reached set with fuel equal to the number
//! of states: a round that adds no state is a fixed point, and a state is
//! added once. A state out of range is never reached. Translated and
//! proved (`proofs/Writfold/Invariant.lean`), linked to
//! `Calculus.Invariant`. A witness path for a broken invariant is found
//! by the reader and checked by `walk::chain` (`Calculus.chain`).
use alloc::vec::Vec;

/// Whether `seen[i]`, false out of range.
pub fn at(seen: &[bool], i: usize) -> bool {
    if i < seen.len() { seen[i] } else { false }
}

/// Whether some change leads to `t` from a state that was reached.
pub fn entered(from: &[usize], to: &[usize], seen: &[bool], t: usize) -> bool {
    let mut e = 0;
    while e < from.len() && e < to.len() {
        let a = from[e];
        let b = to[e];
        if b == t && at(seen, a) {
            return true;
        }
        e += 1;
    }
    false
}

/// One round: a state other than `blocked` is reached when it was, or a
/// change leads to it from a state that was.
pub fn grow(from: &[usize], to: &[usize], seen: &[bool], blocked: usize) -> Vec<bool> {
    let mut out: Vec<bool> = Vec::new();
    let mut t = 0;
    while t < seen.len() {
        let was = seen[t];
        let now = if t == blocked {
            false
        } else if was {
            true
        } else {
            entered(from, to, seen, t)
        };
        out.push(now);
        t += 1;
    }
    out
}

/// The states reached in no change: `x`, unless it is `blocked`.
pub fn seed(n: usize, x: usize, blocked: usize) -> Vec<bool> {
    let mut out: Vec<bool> = Vec::new();
    let mut t = 0;
    while t < n {
        out.push(t == x && t != blocked);
        t += 1;
    }
    out
}

/// The states reached from `x` without visiting `blocked`: `n` rounds.
pub fn reach(from: &[usize], to: &[usize], n: usize, x: usize, blocked: usize) -> Vec<bool> {
    let mut seen = seed(n, x, blocked);
    let mut round = 0;
    while round < n {
        seen = grow(from, to, &seen, blocked);
        round += 1;
    }
    seen
}

/// "Never a -> b" holds: no sequence of written changes leads from `a`
/// to `b`. (`n` is no state, so nothing is blocked.)
pub fn no_path(from: &[usize], to: &[usize], n: usize, a: usize, b: usize) -> bool {
    let seen = reach(from, to, n, a, n);
    !at(&seen, b)
}

/// "Through z" holds: every path from `a` to `b` visits `z`.
pub fn passes_via(from: &[usize], to: &[usize], n: usize, a: usize, b: usize, z: usize) -> bool {
    let seen = reach(from, to, n, a, z);
    !at(&seen, b)
}

/// "Reaches final" holds: some state reached from `a` is final.
pub fn can_finish(from: &[usize], to: &[usize], finals: &[bool], n: usize, a: usize) -> bool {
    let seen = reach(from, to, n, a, n);
    let mut t = 0;
    while t < n {
        if at(&seen, t) && at(finals, t) {
            return true;
        }
        t += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    // 0 -> 1 -> 2 (final), 1 -> 3, 3 -> 1, 4 alone.
    const FROM: [usize; 4] = [0, 1, 1, 3];
    const TO: [usize; 4] = [1, 2, 3, 1];
    const FINALS: [bool; 5] = [false, false, true, false, false];

    #[test]
    fn no_path_holds_and_breaks() {
        assert!(no_path(&FROM, &TO, 5, 2, 0));
        assert!(no_path(&FROM, &TO, 5, 4, 0));
        assert!(!no_path(&FROM, &TO, 5, 0, 2));
        assert!(!no_path(&FROM, &TO, 5, 0, 3));
        assert!(!no_path(&FROM, &TO, 5, 0, 0));
        assert!(no_path(&[], &[], 5, 0, 1));
    }

    #[test]
    fn through_holds_and_breaks() {
        assert!(passes_via(&FROM, &TO, 5, 0, 2, 1));
        assert!(passes_via(&FROM, &TO, 5, 0, 2, 0));
        assert!(passes_via(&FROM, &TO, 5, 0, 2, 2));
        assert!(!passes_via(&FROM, &TO, 5, 0, 2, 3));
        assert!(!passes_via(&FROM, &TO, 5, 0, 3, 2));
        assert!(passes_via(&FROM, &TO, 5, 4, 0, 1));
    }

    #[test]
    fn can_finish_holds_and_breaks() {
        assert!(can_finish(&FROM, &TO, &FINALS, 5, 0));
        assert!(can_finish(&FROM, &TO, &FINALS, 5, 3));
        assert!(can_finish(&FROM, &TO, &FINALS, 5, 2));
        assert!(!can_finish(&FROM, &TO, &FINALS, 5, 4));
        assert!(!can_finish(&FROM, &TO, &[false; 5], 5, 0));
        assert!(!can_finish(&[1], &[3], &FINALS, 5, 1));
    }

    #[test]
    fn a_cycle_ends_the_search() {
        let (from, to) = ([0, 1, 2], [1, 2, 0]);
        assert!(!no_path(&from, &to, 4, 0, 2));
        assert!(no_path(&from, &to, 4, 0, 3));
        assert!(!can_finish(&from, &to, &[false, false, false, true], 4, 0));
    }

    #[test]
    fn a_chain_as_long_as_the_states_is_reached() {
        let n = 6;
        let from: Vec<usize> = (0..n - 1).collect();
        let to: Vec<usize> = (1..n).collect();
        assert!(!no_path(&from, &to, n, 0, n - 1));
        assert!(no_path(&from, &to, n, n - 1, 0));
        assert!(passes_via(&from, &to, n, 0, n - 1, 3));
    }

    #[test]
    fn out_of_range_is_never_reached() {
        assert!(no_path(&FROM, &TO, 5, 0, 9));
        assert!(no_path(&FROM, &TO, 5, 9, 2));
        assert_eq!(reach(&FROM, &TO, 5, 9, 5), vec![false; 5]);
        assert!(!can_finish(&FROM, &TO, &[true], 5, 9));
    }
}
