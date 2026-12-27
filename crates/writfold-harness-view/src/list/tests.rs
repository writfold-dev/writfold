use super::*;

fn row(id: &str, off: Option<&str>) -> Row {
    Row {
        id: id.into(),
        label: id.into(),
        marks: Vec::new(),
        middle: format!("what {id} is"),
        right: "in use".into(),
        off: off.map(str::to_owned),
    }
}

fn rows(count: usize) -> Vec<Row> {
    (0..count).map(|n| row(&format!("r{n}"), None)).collect()
}

fn room(width: usize) -> Room {
    Room {
        draw: crate::cells::Draw::Full,
        width,
        measure: |_| 1,
    }
}

const AROUND: Around<'static> = Around {
    header: Some("rows · enter picks · esc closes"),
    more: "type to filter",
};

#[test]
fn the_focus_starts_on_the_first_row_that_can_be_picked() {
    let all = [row("a", Some("not now")), row("b", None), row("c", None)];
    let mut list = List::default();
    assert_eq!(list.key(Key::Enter, &all), Some(Pick::Row("b".into())));
    list.key(Key::Up, &all);
    assert_eq!(
        list.key(Key::Enter, &all),
        Some(Pick::Off("not now".into()))
    );
    let off = [row("a", Some("not now"))];
    assert_eq!(
        List::default().key(Key::Enter, &off),
        Some(Pick::Off("not now".into()))
    );
    assert_eq!(List::default().key(Key::Enter, &[]), None);
}

#[test]
fn the_focus_is_a_row_and_not_a_place() {
    let mut all = rows(3);
    let mut list = List::default();
    list.key(Key::Down, &all);
    all.insert(0, row("new", None));
    assert_eq!(list.key(Key::Enter, &all), Some(Pick::Row("r1".into())));
    all.retain(|row| row.id != "r1");
    assert_eq!(list.key(Key::Enter, &all), Some(Pick::Row("new".into())));
}

/// #1703: rows that arrive late move no focus; a key does.
#[test]
fn a_focus_once_shown_is_held_until_a_key_moves_it() {
    let mut all = rows(3);
    let mut list = List::default();
    list.drawn(&all);
    all.insert(0, row("new", None));
    assert_eq!(list.at(&all), Some(1), "still r0");
    list.drawn(&all);
    assert_eq!(list.key(Key::Enter, &all), Some(Pick::Row("r0".into())));
    list.key(Key::Up, &all);
    assert_eq!(list.key(Key::Enter, &all), Some(Pick::Row("new".into())));
    all.remove(0);
    assert_eq!(
        list.at(&all),
        Some(0),
        "the row moved to is gone: the one shown"
    );
    all.remove(0);
    list.drawn(&all);
    assert_eq!(list.at(&all), None, "both are gone: no row takes the focus");
    assert_eq!(list.key(Key::Enter, &all), None);
    list.key(Key::Down, &all);
    assert_eq!(list.key(Key::Enter, &all), Some(Pick::Row("r1".into())));
}

#[test]
fn a_page_moves_by_what_is_shown_and_stops_at_the_ends() {
    let all = rows(20);
    let mut list = List::default();
    for (key, want) in [
        (Key::Up, 0),
        (Key::PageDown, 8),
        (Key::PageDown, 16),
        (Key::PageDown, 19),
        (Key::Down, 19),
        (Key::PageUp, 11),
        (Key::PageUp, 3),
        (Key::PageUp, 0),
    ] {
        assert_eq!(list.key(key, &all), None);
        assert_eq!(list.at(&all), Some(want), "{key:?}");
    }
}

/// At every width: no row wraps, the focused row is on screen, at most
/// eight rows show and the rest are counted.
#[test]
fn every_frame_fits_and_holds_the_focus() {
    for count in [0, 1, 8, 9, 20] {
        let all = rows(count);
        for focus in 0..count.max(1) {
            let list = List::on(format!("r{focus}"));
            for width in 10..80 {
                let drawn = list.lines(&all, AROUND, room(width));
                assert!(drawn.iter().all(|l| l.text.chars().count() <= width));
                let filled = drawn.iter().filter(|l| l.fill == Fill::Focus);
                assert_eq!(filled.count(), usize::from(count > 0));
                let more = usize::from(count > SHOWN);
                assert_eq!(drawn.len(), 1 + count.min(SHOWN) + more);
            }
        }
    }
}

#[test]
fn the_right_cell_goes_first_and_a_row_that_is_off_still_says_why() {
    let all = [row("a", Some("defined twice")), row("b", None)];
    let at = |width| -> Vec<String> {
        let drawn = List::default().lines(&all, AROUND, room(width));
        drawn.into_iter().map(|line| line.text).collect()
    };
    assert_eq!(
        at(60)[1..],
        [
            "  a  what a is  defined twice".to_owned(),
            "❯ b  what b is  in use".to_owned()
        ]
    );
    assert_eq!(
        at(24)[1..],
        ["  a  defined twice".to_owned(), "❯ b  what b is".to_owned()]
    );
    assert_eq!(at(12)[2], "❯ b  what b…");
}

#[test]
fn matched_letters_are_accented_on_whole_characters_at_60_and_120_columns() {
    let rows = [
        Row {
            id: "/show-plan".into(),
            label: "/show-plan".into(),
            marks: vec![(6, 10)],
            middle: "the run's plan and its gates".into(),
            right: String::new(),
            off: None,
        },
        Row {
            id: "/skills café".into(),
            label: "café".into(),
            marks: vec![(3, 5)],
            middle: "non-ascii".into(),
            right: String::new(),
            off: None,
        },
    ];
    for width in [60, 120] {
        let drawn = List::default().lines(&rows, AROUND, room(width));
        assert_eq!(drawn.len(), 3);
        let first = &drawn[1];
        assert!(first.text.starts_with("❯ /show-plan"), "{}", first.text);
        // `❯ ` is 4 UTF-8 bytes (`❯` = 3 bytes + ` ` = 1 byte).
        let lane = "❯ ".len();
        assert!(
            first.marks.contains(&(lane + 6, Tone::Accent)),
            "{:?}",
            first.marks
        );
        assert!(
            first.marks.contains(&(lane + 10, Tone::Plain)),
            "{:?}",
            first.marks
        );
        let second = &drawn[2];
        assert!(second.text.starts_with("  café"), "{}", second.text);
        for &(at, _) in &second.marks {
            assert!(second.text.is_char_boundary(at), "width={width} at={at}");
        }
        assert!(
            second.marks.contains(&(2 + 3, Tone::Accent)),
            "{:?}",
            second.marks
        );
        assert!(
            second.marks.contains(&(2 + 5, Tone::Plain)),
            "{:?}",
            second.marks
        );
    }
}
