//! The pager's row and the share's arithmetic; the line's frames are in
//! `tests/status.rs`.
use super::*;

fn one(_: char) -> usize {
    1
}

fn room(width: usize) -> Room {
    Room {
        draw: crate::markdown::Draw::Full,
        width,
        measure: one,
    }
}

#[test]
fn a_window_never_reads_emptier_than_it_is() {
    for (used, window, want) in [
        (0, 1_050_000, Some(0)),
        (1, 1_050_000, Some(1)),
        (10_500, 1_050_000, Some(1)),
        (10_501, 1_050_000, Some(2)),
        (1_050_000, 1_050_000, Some(100)),
        (9_999_999, 1_050_000, Some(100)),
        (5, 0, None),
        (u64::MAX, 7, None),
    ] {
        assert_eq!(percent(used, window), want, "{used} of {window}");
    }
}

/// What is left is said from what is used, rounded against the operator,
/// and is 0% only when all is used.
#[test]
fn what_is_left_is_nothing_only_when_all_is_used() {
    for of in [1, 7, 100, 180_000, u64::MAX] {
        for used in [0, 1, of.saturating_sub(1), of, of.saturating_add(1)] {
            let got = left(used, of);
            assert_eq!(got == Some(0), used >= of, "{used} of {of}: {got:?}");
        }
    }
    assert_eq!(left(0, 180_000), Some(100));
    assert_eq!(left(1, 180_000), Some(99));
    assert_eq!(left(46_800, 180_000), Some(74));
    assert_eq!(left(5, 0), None);
}

#[test]
fn a_share_is_low_from_twenty_and_nearly_none_from_five() {
    let got = [21, 20, 6, 5, 0].map(level);
    assert_eq!(
        got,
        [
            Level::Fine,
            Level::Low,
            Level::Low,
            Level::Last,
            Level::Last
        ]
    );
}

#[test]
fn a_meter_is_empty_only_of_nothing_and_full_only_of_all() {
    for (left, lit) in [(0, 0), (1, 1), (4, 1), (38, 4), (74, 7), (99, 9), (100, 10)] {
        assert_eq!(cells::lit(left), lit, "{left}");
    }
}

/// A screen's last row never wraps: a wrapped one scrolls the first line
/// off the screen. `esc` never goes, and no key moves when the rows shown do.
#[test]
fn a_screens_row_fits_keeps_esc_and_holds_still() {
    let pager = hints(Held::Pager);
    let at = |width, from: usize| {
        let place = [format!("help · rows {from}–55 of 55"), format!("{from}–55")];
        screen_row((&pager, &[]), &place, None, room(width)).text
    };
    for width in 10..140 {
        let text = at(width, 1);
        assert!(text.chars().count() <= width, "{width}: {text}");
        assert!(
            width < 39 || text.starts_with("  esc back"),
            "{width}: {text}"
        );
        let keys = |row: &str| {
            row.split("help")
                .next()
                .map(str::trim_end)
                .map(str::to_owned)
        };
        if width >= 117 {
            assert_eq!(keys(&at(width, 1)), keys(&at(width, 44)), "{width}");
        }
    }
    let wide = at(160, 1);
    assert!(wide.contains("g G the top, the end"), "{wide}");
    assert!(wide.ends_with("help · rows 1–55 of 55"), "{wide}");
}
