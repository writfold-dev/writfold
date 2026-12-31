//! Harness background self-update decisions (#1381,
//! `docs/rfcs/2026-12-31-harness-self-update.md`, `proofs/Calculus/Update.lean`).
//!
//! Four pure decisions:
//! 1. [`newer`]: strict release ordering (`major.minor.patch`, with stable
//!    strictly greater than `-dev.*` of the same triple, and `(dev, dev_patch)`
//!    ordered lexicographically between two dev releases).
//! 2. [`eligible`]: channel gating — dev releases go only to dev builds,
//!    never to stable builds, never to the same version, and never downgrade.
//! 3. [`decide`]: whether to skip, notify only, or fetch and apply, given
//!    the operator's `[update] mode`, candidate eligibility, install-folder
//!    writability, and whether an external package manager owns the binaries.
//! 4. [`check_due`]: whether a background update check is due given the
//!    operator's mode, current timestamp, prior check timestamp, and cooldown.

/// A parsed Writfold release version (`major.minor.patch` or
/// `major.minor.patch-dev.N[.P]`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    /// `true` when this version is a `-dev.*` pre-release.
    pub is_dev: bool,
    /// First numeric segment after `-dev.` (0 when `is_dev == false`).
    pub dev: u32,
    /// Optional second numeric segment after `-dev.N.` (0 when absent or stable).
    pub dev_patch: u32,
}

/// The operator's `[update] mode` setting in `~/.config/writfold/harness.toml`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    /// Make no update requests and surface no update notices.
    Off,
    /// Check on cooldown and report an eligible newer version without downloading.
    Notify,
    /// Check on cooldown, download and verify both binaries, and swap atomically.
    Auto,
}

/// What the harness does for a discovered release candidate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    /// Do nothing (mode is off or candidate is not an eligible upgrade).
    Skip,
    /// Tell the operator a newer version is available without replacing files.
    Notify,
    /// Download, verify SHA-256 of both binaries, and swap atomically with rollback.
    Apply,
}

/// Whether `candidate` is strictly newer than `current` in release order.
///
/// Compares `(major, minor, patch)` lexicographically; on the same triple, a
/// stable release is strictly newer than any `-dev.*` release, and two
/// `-dev.*` releases compare `(dev, dev_patch)` lexicographically.
pub fn newer(current: Version, candidate: Version) -> bool {
    if candidate.major != current.major {
        return candidate.major > current.major;
    }
    if candidate.minor != current.minor {
        return candidate.minor > current.minor;
    }
    if candidate.patch != current.patch {
        return candidate.patch > current.patch;
    }
    if current.is_dev && !candidate.is_dev {
        return true;
    }
    if !current.is_dev && candidate.is_dev {
        return false;
    }
    if !current.is_dev && !candidate.is_dev {
        return false;
    }
    if candidate.dev != current.dev {
        return candidate.dev > current.dev;
    }
    candidate.dev_patch > current.dev_patch
}

/// Whether `candidate` is an eligible upgrade from `current`.
///
/// Development releases are offered only to development builds, and a
/// candidate must be strictly newer (never same version, never downgrade).
pub fn eligible(current: Version, candidate: Version) -> bool {
    if candidate.is_dev && !current.is_dev {
        return false;
    }
    newer(current, candidate)
}

/// Decide whether to skip, notify only, or apply `candidate` for `current`.
///
/// `Mode::Off` or an ineligible candidate always skips. `Mode::Notify`, an
/// unwritable install folder, or an externally managed install falls back to
/// `Action::Notify` and never replaces binaries on disk.
pub fn decide(
    mode: Mode,
    current: Version,
    candidate: Version,
    writable: bool,
    external_manager: bool,
) -> Action {
    match mode {
        Mode::Off => return Action::Skip,
        Mode::Notify | Mode::Auto => {}
    }
    if !eligible(current, candidate) {
        return Action::Skip;
    }
    match mode {
        Mode::Off => Action::Skip,
        Mode::Notify => Action::Notify,
        Mode::Auto => {
            if writable && !external_manager {
                Action::Apply
            } else {
                Action::Notify
            }
        }
    }
}

/// Whether a background update check is due at `now_s`.
///
/// Never due when `mode` is `Mode::Off`. Always due when no previous check is
/// recorded (`has_last == false`). Otherwise due iff `now_s >= last_checked_s`
/// and `now_s - last_checked_s >= cooldown_s`.
pub fn check_due(
    mode: Mode,
    now_s: u64,
    last_checked_s: u64,
    has_last: bool,
    cooldown_s: u64,
) -> bool {
    match mode {
        Mode::Off => return false,
        Mode::Notify | Mode::Auto => {}
    }
    if !has_last {
        return true;
    }
    if now_s < last_checked_s {
        return false;
    }
    now_s - last_checked_s >= cooldown_s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stable(major: u32, minor: u32, patch: u32) -> Version {
        Version {
            major,
            minor,
            patch,
            is_dev: false,
            dev: 0,
            dev_patch: 0,
        }
    }

    fn dev(major: u32, minor: u32, patch: u32, dev: u32, dev_patch: u32) -> Version {
        Version {
            major,
            minor,
            patch,
            is_dev: true,
            dev,
            dev_patch,
        }
    }

    #[test]
    fn channel_and_order_rules() {
        let s1 = stable(0, 7, 0);
        let s2 = stable(0, 7, 1);
        let d11 = dev(0, 7, 0, 11, 0);
        let d12 = dev(0, 7, 0, 12, 0);
        let d12_1 = dev(0, 7, 0, 12, 1);
        let d_next = dev(0, 8, 0, 1, 0);

        assert!(!eligible(s1, s1));
        assert!(!eligible(d12, d12));
        assert!(eligible(s1, s2));
        assert!(!eligible(s2, s1));
        assert!(!eligible(s1, d_next));
        assert!(eligible(d11, d12));
        assert!(eligible(d12, d12_1));
        assert!(!eligible(d12, d11));
        assert!(eligible(d12, s1));
        assert!(!eligible(s1, d12));
    }

    #[test]
    fn decide_respects_mode_writability_and_external_manager() {
        let cur = dev(0, 7, 0, 11, 0);
        let cand = dev(0, 7, 0, 12, 0);
        assert_eq!(decide(Mode::Off, cur, cand, true, false), Action::Skip);
        assert_eq!(decide(Mode::Auto, cur, cur, true, false), Action::Skip);
        assert_eq!(decide(Mode::Notify, cur, cand, true, false), Action::Notify);
        assert_eq!(decide(Mode::Auto, cur, cand, false, false), Action::Notify);
        assert_eq!(decide(Mode::Auto, cur, cand, true, true), Action::Notify);
        assert_eq!(decide(Mode::Auto, cur, cand, true, false), Action::Apply);
    }

    #[test]
    fn check_due_enforces_mode_and_cooldown() {
        assert!(!check_due(Mode::Off, 100_000, 0, false, 86_400));
        assert!(check_due(Mode::Auto, 100, 0, false, 86_400));
        assert!(check_due(Mode::Notify, 100, 0, false, 86_400));
        assert!(!check_due(Mode::Auto, 86_399, 0, true, 86_400));
        assert!(check_due(Mode::Auto, 86_400, 0, true, 86_400));
        assert!(!check_due(Mode::Auto, 50, 100, true, 10));
    }
}
