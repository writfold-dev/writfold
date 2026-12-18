//! Every range over short sources against the laws.
use super::*;
use crate::native::read::Stop;

#[test]
fn coverage_over_every_short_range() {
    let source = b"abcde";
    for begin in 0..=6usize {
        for end in 0..=6usize {
            let wanted = Range {
                begin,
                end,
                stop: Stop::Eof,
            };
            let text: &[u8] = if begin <= end && end <= 5 {
                &source[begin..end]
            } else {
                b""
            };
            for exact in [false, true] {
                let reported = if exact { Some(wanted) } else { None };
                let c = cover(source, wanted, reported, 5, text);
                if !exact || begin > end || end > 5 {
                    assert_eq!(c, Cover::Unknown);
                } else if begin == 0 && end == 5 {
                    assert_eq!(c, Cover::Whole);
                } else {
                    assert_eq!(c, Cover::Partial(5 - (end - begin)));
                }
            }
        }
    }
}

#[test]
fn saw_needs_a_record_and_a_known_coverage() {
    for c in [Cover::Whole, Cover::Partial(3), Cover::Unknown] {
        for whole in [false, true] {
            assert!(!saw(c, false, whole));
            assert_eq!(
                saw(c, true, whole),
                c == Cover::Whole || (matches!(c, Cover::Partial(_)) && !whole)
            );
        }
    }
}
