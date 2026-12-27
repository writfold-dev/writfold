//! A command longer than its window: the keys mean what they mean on a short
//! one, and none answers what was not read (#1309).
use super::super::*;
use super::{Reader, answered, ask, room};
use draft::Row;

/// A script of `lines` lines given as a here-document, outside the sandbox.
fn script(lines: usize) -> AskRow {
    let body: String = (1..=lines).map(|n| format!("step_{n}()\n")).collect();
    let mut row = ask(1, &format!("python3 - <<'PY'\n{body}PY"), None);
    row.detail.rung = "no sandbox".into();
    row
}

fn scroll(reader: &Reader) -> usize {
    reader.boxed.draft().map_or(0, |draft| draft.scroll)
}

#[test]
fn up_then_enter_shows_more_of_a_long_command_and_never_refuses_it() {
    let short = [script(0)];
    assert_eq!(
        answered(&short, &[Key::Up, Key::Enter]),
        [(Answer::Once, None)]
    );
    let long = [script(12)];
    let mut reader = Reader::new(&long, false);
    assert_eq!(reader.press(Key::Up, &long), []);
    assert_eq!(reader.row(&long), Some(Row::Yes));
    assert_eq!(reader.press(Key::Enter, &long), []);
    assert!(scroll(&reader) > 0, "Enter pages");
    assert_eq!(reader.row(&long), Some(Row::Yes));
}

#[test]
fn a_key_that_means_yes_pages_until_the_last_row() {
    let asks = [script(12)];
    // Fourteen rows in windows of six: the second page brings the last row.
    let replies = answered(&asks, &[Key::Yes, Key::Yes]);
    assert_eq!(replies, []);
    for yes in [vec![Key::Yes], vec![Key::Digit(1)]] {
        let keys = [vec![Key::Yes, Key::Yes], yes, vec![Key::Enter]].concat();
        assert_eq!(answered(&asks, &keys), [(Answer::Once, None)], "{keys:?}");
    }
    // Refusing never waits.
    for no in [Key::No, Key::Esc, Key::Enter] {
        assert_eq!(answered(&asks, &[no]), [(Answer::Refuse, None)]);
    }
}

#[test]
fn up_and_down_move_and_pgdn_and_space_page() {
    let asks = [script(30)];
    let mut reader = Reader::new(&asks, false);
    reader.press(Key::Down, &asks);
    assert_eq!((reader.row(&asks), scroll(&reader)), (Some(Row::Say), 0));
    reader.press(Key::Up, &asks);
    reader.press(Key::PageDown, &asks);
    assert_eq!((reader.row(&asks), scroll(&reader)), (Some(Row::No), 6));
    reader.press(Key::Char(' '), &asks);
    assert_eq!(scroll(&reader), 12);
    reader.press(Key::PageUp, &asks);
    assert_eq!(scroll(&reader), 6);
    reader.press(Key::Wheel(true), &asks);
    assert_eq!(scroll(&reader), 9);
}

/// The press that brings the last row answers nothing, and the box takes an
/// answer again only [`ARM_MS`] after that frame.
#[test]
fn the_last_page_is_looked_at_before_a_yes_counts() {
    let asks = [script(6)];
    let mut boxed = Box::new(&asks, false);
    boxed.laid(&asks, room(80));
    boxed.arm(true);
    boxed.tick(0, true);
    boxed.tick(ARM_MS, false);
    assert_eq!(boxed.key(Key::PageDown, &asks), []);
    boxed.laid(&asks, room(80));
    boxed.tick(ARM_MS, true);
    boxed.tick(2 * ARM_MS - 1, false);
    assert_eq!(boxed.key(Key::Yes, &asks), []);
    assert_eq!(boxed.key(Key::Enter, &asks), []);
    boxed.tick(2 * ARM_MS, false);
    assert_eq!(boxed.key(Key::Yes, &asks), [], "careful: to Yes");
    assert_eq!(boxed.key(Key::Enter, &asks).len(), 1);
}

#[test]
fn the_window_is_as_tall_as_the_screen_allows() {
    let asks = [script(28)];
    let drawn = |height| {
        let mut boxed = Box::new(&asks, false);
        boxed.height = Some(height);
        boxed.laid(&asks, room(100));
        let shown = (boxed
            .paint(&asks, &|_| "main".into(), room(100))
            .lines
            .iter())
        .filter(|line| line.text.contains("step_"))
        .count();
        let read = boxed.draft().is_some_and(|draft| draft.seen_end);
        (shown, read, boxed)
    };
    let (small, read, _) = drawn(24);
    assert!(!read && small <= WINDOW, "{small}");
    let (mid, read, boxed) = drawn(40);
    assert!(!read && mid > WINDOW, "{mid}");
    let rows = boxed
        .paint(&asks, &|_| "main".into(), room(100))
        .lines
        .len();
    assert!(rows <= 35, "{rows} rows on a screen of 40");
    // Thirty rows of command on sixty of screen: read at the first frame.
    let (all, read, _) = drawn(60);
    assert!(read && all == 28, "{all}");
}

/// The pager that has shown the command's last row has read it.
#[test]
fn what_the_pager_showed_is_read() {
    let asks = [script(30)];
    let mut reader = Reader::new(&asks, false);
    let total = whole(&asks[0], "main", room(80)).len();
    assert_eq!(command_seen(&asks[0], room(80), 10), 0);
    reader
        .boxed
        .read_to(command_seen(&asks[0], room(80), total));
    assert_eq!(
        reader.press(Key::Yes, &asks),
        [],
        "not before the next frame"
    );
    assert_eq!(reader.press(Key::Yes, &asks), [], "careful: to Yes");
    assert_eq!(reader.press(Key::Enter, &asks).len(), 1);
}
