//! Pure line-provenance join kernels for `kb why PATH:LINE` (#1405,
//! RFC `2026-12-30-why-path-line`).
//!
//! - `hunk_covers`: whether a recorded 1-based inclusive hunk range
//!   `[start, end]` covers `line`.
//! - `attribution_status`: classifies a line's provenance join from exact
//!   commit match, content-digest match, commit-stand-in hop, and index
//!   freshness.
//! - `known_author`: whether an attribution status carries a witnessed
//!   provenance record (`Unrecorded` and `StaleIndex` never claim a person
//!   or recorded author).

/// Result of joining a blamed line against indexed provenance records.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Attribution {
    /// Exact commit matched a provenance record on a fresh index.
    Current,
    /// Commit was rewritten; matched via preserved hunk content digest.
    MovedByContent,
    /// Commit was rewritten; matched via recorded commit-stand-in hop.
    MovedByHop,
    /// No provenance record matched: does not show a person wrote it.
    Unrecorded,
    /// The index is stale/behind: provenance may be incomplete or outdated.
    StaleIndex,
}

/// Whether a recorded 1-based inclusive hunk range `[start, end]` covers
/// `line`. A zero line or inverted range (`end < start`) covers nothing.
pub fn hunk_covers(start: u32, end: u32, line: u32) -> bool {
    start >= 1 && line >= start && line <= end
}

/// Classify line provenance from exact commit match, content-digest match,
/// recorded commit-stand-in hop, and whether the index is stale.
///
/// A stale index always yields `StaleIndex` so an incomplete index is never
/// certified `Current` or `Unrecorded`.
pub fn attribution_status(
    commit_matches: bool,
    content_matches: bool,
    has_hop: bool,
    index_stale: bool,
) -> Attribution {
    if index_stale {
        Attribution::StaleIndex
    } else if commit_matches {
        Attribution::Current
    } else if content_matches {
        Attribution::MovedByContent
    } else if has_hop {
        Attribution::MovedByHop
    } else {
        Attribution::Unrecorded
    }
}

/// Whether `status` carries a witnessed provenance record.
/// `Unrecorded` ("no record: this does not show a person wrote it") and
/// `StaleIndex` never claim a known author.
pub fn known_author(status: Attribution) -> bool {
    match status {
        Attribution::Current | Attribution::MovedByContent | Attribution::MovedByHop => true,
        Attribution::Unrecorded | Attribution::StaleIndex => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunk_covers_checks_inclusive_one_based_bounds() {
        assert!(!hunk_covers(0, 10, 0));
        assert!(!hunk_covers(0, 10, 1));
        assert!(!hunk_covers(5, 3, 4));
        assert!(!hunk_covers(5, 8, 4));
        assert!(hunk_covers(5, 8, 5));
        assert!(hunk_covers(5, 8, 6));
        assert!(hunk_covers(5, 8, 8));
        assert!(!hunk_covers(5, 8, 9));
        assert!(hunk_covers(1, 1, 1));
    }

    #[test]
    fn attribution_status_precedence_and_known_author() {
        for cm in [false, true] {
            for bm in [false, true] {
                for hh in [false, true] {
                    let s = attribution_status(cm, bm, hh, true);
                    assert_eq!(s, Attribution::StaleIndex);
                    assert!(!known_author(s));
                }
            }
        }
        assert_eq!(
            attribution_status(true, false, false, false),
            Attribution::Current
        );
        assert_eq!(
            attribution_status(false, true, true, false),
            Attribution::MovedByContent
        );
        assert_eq!(
            attribution_status(false, false, true, false),
            Attribution::MovedByHop
        );
        assert_eq!(
            attribution_status(false, false, false, false),
            Attribution::Unrecorded
        );
        assert!(known_author(Attribution::Current));
        assert!(known_author(Attribution::MovedByContent));
        assert!(known_author(Attribution::MovedByHop));
        assert!(!known_author(Attribution::Unrecorded));
        assert!(!known_author(Attribution::StaleIndex));
    }
}
