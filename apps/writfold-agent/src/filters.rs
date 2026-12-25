//! What a Git filter gets to do in the host's own Git calls. In `open`, as
//! long as nothing of the session was held in the sandbox, it runs as
//! configured; elsewhere a filter program inside the work tree refuses the
//! call.
use std::sync::atomic::{AtomicBool, Ordering};
use writfold_harness::event::{Mode, ModeShown};
use writfold_runtime::git::host::sandbox_has_written;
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
    pick(OPEN.load(Ordering::Relaxed), sandbox_has_written())
}

fn pick(open: bool, written: bool) -> Programs {
    match (written, open) {
        (true, _) => Programs::CheckedAfterSandbox,
        (false, true) => Programs::Unchecked,
        (false, false) => Programs::Checked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_runs_them_only_while_the_sandbox_has_written_nothing() {
        assert_eq!(pick(true, false), Programs::Unchecked);
        assert_eq!(pick(false, false), Programs::Checked);
        for open in [true, false] {
            assert_eq!(pick(open, true), Programs::CheckedAfterSandbox);
        }
    }

    /// In open, a child without a right that has started no command: the
    /// host's next Git start is checked.
    #[test]
    fn a_child_held_in_ends_the_unchecked_runs() {
        writfold_runtime::git::host::child_held_in();
        assert_eq!(programs(), Programs::CheckedAfterSandbox);
    }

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
