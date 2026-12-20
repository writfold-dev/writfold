//! A file a shell call wrote where a write rule applies (RFC
//! 2026-12-19-shell-written-files, #748): what a comparison of the tree
//! before and after a shell call owes.
//!
//! The files that changed between the two states are numbered by the
//! caller. `taken[i]` says some write rule's `paths` take file `i`;
//! `judged[i]` says a judged write of that path lies between the two
//! states (an edit tool's own call, judged at its own site). [`owed`] is
//! the files that are taken and not judged: the report. It is law U over
//! a listing (`Calculus.owedOf`): the taken files are the listing, the
//! judged ones the cover. [`found`] says whether the call left an
//! unjudged write, and says "it left none" only from two states that were
//! both taken (`Calculus.search`, the law of `clean_needs_complete`).
//!
//! The judgement of each reported file is [`super::decide`] for the rule
//! and its effect on the call is [`super::effect`] with `Mode::Audit`:
//! the report never refuses. Taking a state, which files changed, which
//! repositories a call acts on and every output are the caller's (tested).
use super::Fact;
use super::require::Looked;
use alloc::vec::Vec;

/// The indices of the files a write rule takes that no judged write
/// covers, in order. A file with no `judged` entry is not judged; a
/// `judged` entry past the files is nothing.
pub fn owed(taken: &[bool], judged: &[bool]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < taken.len() {
        let covered = i < judged.len() && judged[i];
        if taken[i] && !covered {
            out.push(i);
        }
        i += 1;
    }
    out
}

/// Whether the call left an unjudged write: met when `owed` is not zero
/// (one file is a witness in any universe); unmet only when both states
/// were taken; unknown otherwise (a state not taken in time, or not
/// readable, is never an empty report).
pub fn found(before: Looked, after: Looked, owed: usize) -> Fact {
    if owed != 0 {
        Fact::Met
    } else if matches!((before, after), (Looked::Read, Looked::Read)) {
        Fact::Unmet
    } else {
        Fact::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn a_taken_file_nobody_judged_is_owed() {
        assert_eq!(
            owed(&[true, true, false, true], &[false, true, false, false]),
            vec![0, 3]
        );
        assert!(owed(&[true], &[true]).is_empty());
        assert_eq!(owed(&[true, true], &[]), vec![0, 1]);
        assert!(owed(&[false, false], &[false, false]).is_empty());
        assert_eq!(owed(&[true], &[true, true, true]), Vec::<usize>::new());
    }

    #[test]
    fn nothing_is_said_clean_from_a_state_not_taken() {
        let look = |i: usize| match i {
            0 => Looked::No,
            1 => Looked::Failed,
            _ => Looked::Read,
        };
        for b in 0..3 {
            for a in 0..3 {
                let both = b == 2 && a == 2;
                let got = found(look(b), look(a), 0);
                assert_eq!(got, if both { Fact::Unmet } else { Fact::Unknown });
                assert_eq!(found(look(b), look(a), 3), Fact::Met);
            }
        }
    }
}
