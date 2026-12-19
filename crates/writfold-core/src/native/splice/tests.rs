//! The occurrence search the batch kernel stands on.
use super::*;

#[test]
fn overlapping_occurrences_are_ambiguous() {
    assert_eq!(locate(b"aaa", b"aa"), Hits::Many);
    assert_eq!(locate(b"aab", b"ab"), Hits::One(1));
}
