//! Gate inputs (#116, `docs/rfcs/2026-12-04-gate-inputs.md`): a command
//! gate may declare the configuration files and directories its checker
//! reads beside its definition (`inputs = ["vale.ini", "styles/"]`). Their
//! membership and bytes are part of what the definition means, so they
//! enter its digest, and every reader of that digest (a receipt, a
//! statement, a cover row, a candidate's delivery receipt, a plan's pins)
//! goes stale when one of them changes.
//!
//! The caller lists and hashes the inputs; the decisions are here:
//!
//! - [`whole`] (over [`every`]): the inputs bind only when every declared
//!   input was listed and every member read (law U). One that did not read
//!   is a remainder, never an empty inventory, and a definition whose
//!   inputs are not whole binds nothing.
//! - [`held`]: whether the inputs read again after the command are the ones
//!   bound before it: whole again, the same members (membership) and the
//!   same bytes.
//! - [`outcome`]: a command's outcome under its inputs: inputs that did not
//!   hold while it ran make it unknown, never a pass.
//!
//! In the Charon `start_from` list (the whole module);
//! `proofs/Writfold/GateInput.lean` proves every function for every input.

use super::{Ending, Kept, Outcome, outcome_kept};
use alloc::vec::Vec;

/// Whether every flag holds (over none: they do).
pub fn every(flags: &[bool]) -> bool {
    let mut index = 0;
    while index < flags.len() {
        if !flags[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// Whether a gate's declared inputs read whole: every declared input was
/// listed (a file is there; a directory's listing completed within the
/// caps) and every member of every input read. One flag that does not hold
/// is enough: the inventory is not whole, whatever the others say.
pub fn whole(listed: &[bool], members: &[bool]) -> bool {
    every(listed) && every(members)
}

/// Whether the inputs read again after the command (`paths_after`,
/// `digests_after`, whole or not: `whole_after`) are the ones bound before
/// it (`paths`, `digests`): they read whole, the same member paths in the
/// same order, and the same bytes. A member added, removed or renamed is
/// another membership; an edited one is other bytes; either is enough.
pub fn held(
    paths: &[Vec<u8>],
    digests: &[Vec<u8>],
    paths_after: &[Vec<u8>],
    digests_after: &[Vec<u8>],
    whole_after: bool,
) -> bool {
    whole_after
        && super::premise::same_set(paths, paths_after)
        && super::premise::same_set(digests, digests_after)
}

/// A command gate's outcome under its inputs: [`outcome_kept`], with
/// inputs that did not hold while the command ran ([`held`]) counted as a
/// subject that moved, so the result is about no single set of inputs and
/// is unknown. Inputs that held change nothing.
pub fn outcome(
    ending: Ending,
    subject_moved: bool,
    answered: bool,
    kept: Kept,
    held: bool,
) -> Outcome {
    if held {
        outcome_kept(ending, subject_moved, answered, kept)
    } else {
        outcome_kept(ending, true, answered, kept)
    }
}

#[cfg(test)]
mod tests {
    use super::{held, outcome, whole};
    use crate::gate::{Ending, Kept, Outcome, outcome_kept};
    use alloc::vec;
    use alloc::vec::Vec;

    #[test]
    fn one_unread_input_is_not_whole() {
        assert!(whole(&[], &[]));
        assert!(whole(&[true, true], &[true]));
        assert!(!whole(&[true, false], &[true]));
        assert!(!whole(&[true], &[true, false, true]));
        assert!(!whole(&[false], &[]));
    }

    #[test]
    fn membership_bytes_and_reading_each_unhold() {
        let p: Vec<Vec<u8>> = vec![b"styles/a.yml".to_vec(), b"vale.ini".to_vec()];
        let d: Vec<Vec<u8>> = vec![b"sha256:1".to_vec(), b"sha256:2".to_vec()];
        assert!(held(&p, &d, &p, &d, true));
        assert!(held(&[], &[], &[], &[], true));
        assert!(!held(&p, &d, &p, &d, false));
        let renamed: Vec<Vec<u8>> = vec![b"styles/b.yml".to_vec(), b"vale.ini".to_vec()];
        assert!(!held(&p, &d, &renamed, &d, true));
        let edited: Vec<Vec<u8>> = vec![b"sha256:1".to_vec(), b"sha256:3".to_vec()];
        assert!(!held(&p, &d, &p, &edited, true));
        let mut added = p.clone();
        added.push(b"styles/c.yml".to_vec());
        let mut more = d.clone();
        more.push(b"sha256:4".to_vec());
        assert!(!held(&p, &d, &added, &more, true));
        assert!(!held(&added, &more, &p, &d, true));
    }

    #[test]
    fn inputs_that_moved_never_pass() {
        let endings = [
            Ending::Exited(0),
            Ending::Exited(1),
            Ending::Signaled,
            Ending::TimedOut,
            Ending::Error,
        ];
        let kepts = [Kept::Nothing, Kept::All, Kept::Missing];
        for ending in endings {
            for moved in [false, true] {
                for answered in [false, true] {
                    for kept in kepts {
                        let plain = outcome_kept(ending, moved, answered, kept);
                        assert_eq!(outcome(ending, moved, answered, kept, true), plain);
                        let o = outcome(ending, moved, answered, kept, false);
                        assert_ne!(o, Outcome::Pass);
                        assert_eq!(o, outcome_kept(ending, true, answered, kept));
                    }
                }
            }
        }
    }
}
