//! What a call that was stopped while it ran can have left behind (#972,
//! `proofs/Calculus/Stopped.lean`). The host reads what the call was bound
//! to; this decides whether it is counted as uncertain or only its output
//! is unknown.
//!
//! Law (a theorem in `Calculus.Stopped`, linked by `uncertain_implements`):
//! - `read_only_never_uncertain`: a call bound read-only is never
//!   uncertain about the tree: with no write, not outside the sandbox and
//!   nothing reached beyond the machine, it is not uncertain at all.

/// Whether a stopped call is uncertain: it could write (`write`: the tree
/// or a folder), ran outside the sandbox (`outside`), or could change
/// something elsewhere (`beyond`: the network, a commit, a publish).
pub fn uncertain(write: bool, outside: bool, beyond: bool) -> bool {
    if write || outside {
        return true;
    }
    beyond
}

#[cfg(test)]
mod tests {
    use super::uncertain;

    #[test]
    fn only_a_call_that_could_change_something_is_uncertain() {
        assert!(!uncertain(false, false, false));
        assert!(uncertain(true, false, false));
        assert!(uncertain(false, true, false));
        assert!(uncertain(false, false, true));
    }
}
