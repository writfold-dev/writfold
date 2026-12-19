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

#[test]
fn a_search_is_complete_only_when_nothing_was_skipped_or_cut() {
    let none = Skipped {
        too_large: 0,
        not_text: 0,
        unreadable: 0,
        ignored: 0,
    };
    assert_eq!(search_cover(&none, 0), Found::Complete);
    assert_eq!(search_cover(&none, 1), Found::Partial);
    for field in 0..4 {
        let mut skipped = none;
        match field {
            0 => skipped.too_large = 1,
            1 => skipped.not_text = 1,
            2 => skipped.unreadable = 1,
            _ => skipped.ignored = 1,
        }
        assert_eq!(search_cover(&skipped, 0), Found::Partial, "{field}");
    }
    for found in [Found::Complete, Found::Partial] {
        for (recorded, whole) in [(true, true), (true, false), (false, false)] {
            assert!(!search_saw(found, recorded, whole));
        }
    }
}

#[test]
fn only_a_settled_turn_reports_complete() {
    for end in [
        End::Settled,
        End::Unsettled,
        End::Held,
        End::Interrupted,
        End::Spent,
        End::Stopped,
    ] {
        assert_eq!(report(end) == Standing::Complete, end == End::Settled);
    }
}

#[test]
fn a_cut_report_names_the_lines_left() {
    for total in 0..12_u64 {
        for fit in 0..14_u64 {
            match report_cut(total, fit) {
                Kept::Whole => assert!(total <= fit),
                Kept::Partial(left) => {
                    assert!(fit < total);
                    assert_eq!(fit + left, total);
                }
            }
        }
    }
}
