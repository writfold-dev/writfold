//! What a remembered event covered of its subject (#371, #387; RFC
//! 2026-12-04-read-extent): law U at an event (`proofs/Calculus/Extent.lean`).
//!
//! - [`coverage`] is what one read's reported line counts say of its
//!   file: every line from the first ([`Coverage::Whole`]), some
//!   ([`Coverage::Part`]), or nothing told ([`Coverage::Untold`]).
//! - [`chain`] is what reads taken in order say: a read extends the reach
//!   only when it starts at or before the line after it, so a gap adds
//!   nothing; reads that disagree on the file's length, or whose lines lie
//!   outside it, are not an account of it.
//! - [`read_witness`] is whether a remembered read is a witness of a
//!   `saw:file.read:` requirement: the file's digest then and now, both
//!   read and equal, and, when the requirement asks for the whole file, a
//!   whole coverage.
//! - [`told`] is whether a remembered shell line witnesses a pattern, from
//!   whether each of its simple commands is named: the last command of a
//!   line the ledger cut ran past the cut and is no witness.
//!
//! Reading the counts from a harness's event, the ledger line, which lines
//! are judged, what a pattern names and the digests are the caller's
//! (tested). Named function by function in the Charon `start_from` list;
//! `proofs/Writfold/Extent.lean` proves them for every input.

/// The line counts a harness reported with a read: `returned` lines from
/// line `first`, of a file of `total` lines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Lines {
    pub first: u64,
    pub returned: u64,
    pub total: u64,
}

/// What reads say of their file's lines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Coverage {
    /// Every line, from the first.
    Whole,
    /// Some line was left out, or the counts are not an account of the file.
    Part,
    /// No count was reported.
    Untold,
}

/// One read's coverage: `Whole` when it returned every line from the
/// first (or the file has none), `Part` otherwise, `Untold` with no counts.
pub fn coverage(lines: Option<Lines>) -> Coverage {
    match lines {
        None => Coverage::Untold,
        Some(l) => {
            if l.returned == l.total && (l.total == 0 || l.first == 1) {
                Coverage::Whole
            } else {
                Coverage::Part
            }
        }
    }
}

/// Whether a read is of a file of `total` lines and its lines lie in it.
/// A read that returned no line lies anywhere.
pub fn fits(read: Lines, total: u64) -> bool {
    if read.total != total {
        return false;
    }
    if read.returned == 0 {
        return true;
    }
    read.first >= 1
        && read.returned <= total
        && read.first.saturating_sub(1) <= total.saturating_sub(read.returned)
}

/// The reach after one more read: extended to its last line when it starts
/// at or before the line after `reach`, else unchanged.
pub fn extend(reach: u64, read: Lines) -> u64 {
    if read.returned == 0 || read.first == 0 {
        return reach;
    }
    let before = read.first.saturating_sub(1);
    if before > reach {
        return reach;
    }
    let last = before.saturating_add(read.returned);
    if last > reach { last } else { reach }
}

/// Reads of one file taken in the order given: `Untold` for none, `Part`
/// when one does not fit the file the first names, else `Whole` exactly
/// when their reach is the file's last line. `chain(&[l])` is
/// `coverage(Some(l))`.
pub fn chain(reads: &[Lines]) -> Coverage {
    if reads.is_empty() {
        return Coverage::Untold;
    }
    let total = reads[0].total;
    let mut reach = 0;
    let mut i = 0;
    while i < reads.len() {
        if !fits(reads[i], total) {
            return Coverage::Part;
        }
        reach = extend(reach, reads[i]);
        i += 1;
    }
    if reach >= total {
        Coverage::Whole
    } else {
        Coverage::Part
    }
}

/// Whether a remembered read witnesses its requirement: the digest it was
/// recorded with and the file's digest now are both read (not empty) and
/// identical, and, when the whole file is asked for, its coverage is
/// `Whole`.
pub fn read_witness(recorded: &[u8], present: &[u8], cover: Coverage, whole_asked: bool) -> bool {
    if recorded.is_empty() || present.is_empty() {
        return false;
    }
    if !crate::bytes::same(recorded, present) {
        return false;
    }
    if whole_asked {
        return matches!(cover, Coverage::Whole);
    }
    true
}

/// Whether a remembered shell line witnesses a pattern, from whether each
/// of its simple commands, in order, is named by it. A line the ledger cut
/// (`cut`) ran past its last command, which is no witness.
pub fn told(cut: bool, hits: &[bool]) -> bool {
    let n = if cut {
        hits.len().saturating_sub(1)
    } else {
        hits.len()
    };
    let mut i = 0;
    while i < n {
        if hits[i] {
            return true;
        }
        i += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{Coverage, Lines, chain, coverage, read_witness, told};

    const fn l(first: u64, returned: u64, total: u64) -> Lines {
        Lines {
            first,
            returned,
            total,
        }
    }

    #[test]
    fn one_read_is_whole_only_from_the_first_line_to_the_last() {
        assert_eq!(coverage(None), Coverage::Untold);
        assert_eq!(coverage(Some(l(1, 411, 411))), Coverage::Whole);
        assert_eq!(coverage(Some(l(1, 40, 411))), Coverage::Part);
        assert_eq!(coverage(Some(l(2, 411, 411))), Coverage::Part);
        assert_eq!(coverage(Some(l(1, 0, 0))), Coverage::Whole);
        for first in 0..4 {
            for returned in 0..4 {
                for total in 0..4 {
                    let one = l(first, returned, total);
                    assert_eq!(chain(&[one]), coverage(Some(one)), "{one:?}");
                }
            }
        }
    }

    #[test]
    fn reads_in_order_reach_the_last_line_or_leave_a_gap() {
        assert_eq!(chain(&[]), Coverage::Untold);
        let parts = [l(1, 2000, 2411), l(2001, 411, 2411)];
        assert_eq!(chain(&parts), Coverage::Whole);
        let overlap = [l(1, 2000, 2411), l(1500, 912, 2411)];
        assert_eq!(chain(&overlap), Coverage::Whole);
        let gap = [l(1, 2000, 2411), l(2100, 312, 2411)];
        assert_eq!(chain(&gap), Coverage::Part);
        let reversed = [l(2001, 411, 2411), l(1, 2000, 2411)];
        assert_eq!(chain(&reversed), Coverage::Part);
        let disagree = [l(1, 2000, 2411), l(2001, 411, 2412)];
        assert_eq!(chain(&disagree), Coverage::Part);
        let outside = [l(1, 2000, 2411), l(2001, 9999, 2411)];
        assert_eq!(chain(&outside), Coverage::Part);
        let huge = [l(u64::MAX, u64::MAX, u64::MAX)];
        assert_eq!(chain(&huge), Coverage::Part);
    }

    #[test]
    fn a_read_witnesses_only_unchanged_bytes_and_the_asked_extent() {
        for cover in [Coverage::Whole, Coverage::Part, Coverage::Untold] {
            let whole = matches!(cover, Coverage::Whole);
            assert!(read_witness(b"a", b"a", cover, false));
            assert_eq!(read_witness(b"a", b"a", cover, true), whole);
            for asked in [false, true] {
                assert!(!read_witness(b"a", b"b", cover, asked));
                assert!(!read_witness(b"", b"", cover, asked));
                assert!(!read_witness(b"a", b"", cover, asked));
            }
        }
    }

    #[test]
    fn a_cut_line_s_last_command_is_no_witness() {
        assert!(told(false, &[false, true]));
        assert!(!told(true, &[false, true]));
        assert!(told(true, &[true, false]));
        assert!(!told(true, &[]));
        assert!(!told(false, &[]));
        assert!(!told(true, &[true]));
    }
}
