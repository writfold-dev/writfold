//! Passing-command witness for `saw:shell.ok:<words>` vs `saw:shell:<words>` (#1635).
//!
//! - `saw:shell:<words>` (`require_ok = false`) is met by any completed
//!   matching command regardless of exit status (zero, non-zero, or older
//!   ledger entries with no recorded exit).
//! - `saw:shell.ok:<words>` (`require_ok = true`) is met ONLY when a matching
//!   command exited with status 0 (`ShellExit::Zero`), refusing non-zero
//!   exits and legacy ledger entries that recorded no exit.

/// The recorded exit status of a shell command in the session ledger.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShellExit {
    /// Legacy ledger line or harness that did not record an exit status (`None`).
    Unrecorded,
    /// Command exited with status 0 (`Some(0)`).
    Zero,
    /// Command exited with a non-zero status (`Some(code)` where `code != 0`).
    NonZero,
}

/// Whether one matching shell ledger entry meets `saw:shell:<words>`
/// (`require_ok = false`) or `saw:shell.ok:<words>` (`require_ok = true`).
pub fn shell_counts(require_ok: bool, exit: ShellExit) -> bool {
    if require_ok {
        matches!(exit, ShellExit::Zero)
    } else {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_ok_requires_zero_and_implies_shell() {
        for exit in [ShellExit::Unrecorded, ShellExit::Zero, ShellExit::NonZero] {
            assert!(shell_counts(false, exit));
            let ok = shell_counts(true, exit);
            assert_eq!(ok, matches!(exit, ShellExit::Zero));
            if ok {
                assert!(shell_counts(false, exit));
            }
        }
    }
}
