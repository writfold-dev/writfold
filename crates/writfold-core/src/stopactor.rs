//! Whose stop a stop rule judges, and whose blocks it spends (#709,
//! `docs/rfcs/2026-12-19-child-start-and-stop.md`).
//!
//! A stop rule without `agents` judges the main agent's stop only; with
//! `agents` it judges the stops of the actors named, by the same scope
//! decision a call's rule uses ([`applies`]). The blocks a rule has spent
//! of its `limit` are counted per actor: a child's turn is continued at
//! most `limit` times, and what one actor spends is nothing of another's.
//!
//! The counts are a list of `(actor, blocked)` entries, one per actor that
//! has been blocked. Reading and writing the counts' file is the caller's.

use crate::guard::{Fact, Mode, applies, stop_spend};
use alloc::vec::Vec;

/// Whether a stop rule judges this actor's stop. `has_agents`: the rule
/// names actors; `main`: the actor is the main agent; `included` and
/// `excluded` are the told facts of the actor against the names (both
/// `Unknown` for a child whose type the host did not tell). Without
/// `agents` only the main agent's stop is judged.
pub fn stop_applies(has_agents: bool, main: bool, included: Fact, excluded: Fact) -> bool {
    if has_agents {
        applies(included, excluded)
    } else {
        main
    }
}

/// What an actor has been blocked so far for one rule.
#[derive(Clone, Copy)]
pub struct Count {
    pub actor: u64,
    pub blocked: usize,
}

/// What this actor has spent: its first entry, or nothing.
pub fn count_of(counts: &[Count], actor: u64) -> usize {
    let mut i = 0;
    while i < counts.len() {
        if counts[i].actor == actor {
            return counts[i].blocked;
        }
        i += 1;
    }
    0
}

/// The counts with this actor's set to `blocked` and every other actor's
/// as it was.
pub fn with_count(counts: &[Count], actor: u64, blocked: usize) -> Vec<Count> {
    let mut out = Vec::new();
    // A slice never has `usize::MAX` elements of a type with a size; the
    // guard makes the function total without an assumption about that.
    if counts.len() == usize::MAX {
        return out;
    }
    let mut i = 0;
    while i < counts.len() {
        if counts[i].actor != actor {
            out.push(counts[i]);
        }
        i += 1;
    }
    out.push(Count { actor, blocked });
    out
}

/// The counts after one stop rule judged this actor's stop: the actor's
/// count moves by [`stop_spend`], nobody else's.
pub fn spend_for(counts: &[Count], actor: u64, mode: Mode, here: bool) -> Vec<Count> {
    let spent = stop_spend(mode, here, count_of(counts, actor));
    with_count(counts, actor, spent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn c(actor: u64, blocked: usize) -> Count {
        Count { actor, blocked }
    }

    #[test]
    fn without_agents_only_main_is_judged() {
        assert!(stop_applies(false, true, Fact::Met, Fact::Unmet));
        assert!(!stop_applies(false, false, Fact::Unknown, Fact::Unknown));
        assert!(!stop_applies(true, false, Fact::Unmet, Fact::Unmet));
        assert!(stop_applies(true, false, Fact::Unknown, Fact::Unknown));
        assert!(!stop_applies(true, false, Fact::Met, Fact::Met));
    }

    #[test]
    fn one_actors_blocks_are_not_anothers() {
        let counts = vec![c(1, 2), c(2, 0)];
        let after = spend_for(&counts, 2, Mode::Enforce, true);
        assert_eq!(count_of(&after, 2), 1);
        assert_eq!(count_of(&after, 1), 2);
        assert_eq!(count_of(&after, 3), 0);
        let audit = spend_for(&counts, 1, Mode::Audit, true);
        assert_eq!(count_of(&audit, 1), 2);
    }
}
