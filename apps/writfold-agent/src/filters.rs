//! What a Git filter gets to do in the host's own Git calls, from the mode
//! in force. In `open` with nothing contained it runs as configured;
//! elsewhere a filter program inside the work tree refuses the call.
use std::sync::atomic::{AtomicBool, Ordering};
use writfold_harness::event::{Mode, ModeShown};
use writfold_runtime::git::start::Programs;

/// One process is one session, and its mode is the session's.
static OPEN: AtomicBool = AtomicBool::new(false);

/// The mode as the session now shows it.
pub(crate) fn follow(shown: &ModeShown) {
    OPEN.store(uncontained(shown), Ordering::Relaxed);
}

/// Open, and no file keeps commands in the sandbox all the same.
fn uncontained(shown: &ModeShown) -> bool {
    shown.mode == Mode::Open && !shown.open_kept
}

/// What a call of the host's passes to Git.
pub(crate) fn programs() -> Programs {
    match OPEN.load(Ordering::Relaxed) {
        true => Programs::Unchecked,
        false => Programs::Checked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_open_with_nothing_contained_runs_them_unchecked() {
        let shown = |mode, open_kept| ModeShown {
            mode,
            open_kept,
            cycle: false,
            ceiling: Mode::Open,
            network: false,
        };
        assert!(uncontained(&shown(Mode::Open, false)));
        assert!(!uncontained(&shown(Mode::Open, true)));
        for mode in [Mode::Confirm, Mode::Auto, Mode::Flow] {
            assert!(!uncontained(&shown(mode, false)));
        }
    }
}
