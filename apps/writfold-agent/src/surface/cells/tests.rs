use super::*;
use crate::edge::Input;
use crate::surface::Surface;
use std::sync::atomic::{AtomicUsize, Ordering};
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::{line::Line, live::Frame, status};

fn wide(letter: char) -> usize {
    match letter {
        '界' => 2,
        '\u{301}' => 0,
        _ => 1,
    }
}

fn rows(text: &str, width: usize) -> Vec<String> {
    lay(text, 0, width, wide, &[]).rows
}

#[test]
fn a_row_is_cut_at_a_word_and_inside_one_only_when_it_is_too_long() {
    assert_eq!(rows("go to a new session", 12), ["go to a new ", "session"]);
    assert_eq!(rows("ab abcdefghij k", 6), ["ab ", "abcdef", "ghij k"]);
    assert_eq!(rows("abc界", 4), ["abc", "界"]);
    assert_eq!(rows("a\n\nb", 4), ["a", "", "b"]);
    assert_eq!(rows("aaaa     bb", 4), ["aaaa", "bb"]);
    // A combining mark takes no cell and stays with its letter.
    assert_eq!(rows("ab cde\u{301}", 3), ["ab ", "cde\u{301}"]);
    assert_eq!(rows("界", 1), ["界"]);
}

#[test]
fn the_cursor_is_on_the_row_its_byte_is_on() {
    let text = "one two three";
    let at = |cursor| lay(text, cursor, 8, wide, &[]).caret;
    assert_eq!(at(0), (0, 0));
    assert_eq!(at(7), (0, 7));
    assert_eq!(at(8), (1, 0));
    assert_eq!(at(13), (1, 5));
    // Past a full row it stands at the start of the next.
    let full = lay("abcdefgh", 8, 8, wide, &[]);
    assert_eq!((full.caret, full.rows.len()), ((1, 0), 2));
}

/// The calls of [`counted`], which one test makes.
static MEASURED: AtomicUsize = AtomicUsize::new(0);

fn counted(_: char) -> usize {
    MEASURED.fetch_add(1, Ordering::Relaxed);
    1
}

/// A full prompt of spaces is one row with thousands hanging off it: they
/// are dropped from the painted row without measuring it again for each.
#[test]
fn a_full_prompt_of_spaces_is_measured_a_fixed_number_of_times() {
    let text = " ".repeat(8192);
    let laid = lay(&text, text.len(), 80, counted, &[]);
    assert_eq!(laid.rows.first().map(String::len), Some(80));
    let measured = MEASURED.load(Ordering::Relaxed);
    assert!(measured <= 4 * text.len(), "{measured} measures");
}

fn golden(width: usize, text: &str, cursor: usize) -> (Vec<String>, Option<(usize, usize)>) {
    let room = Room {
        draw: Draw::Full,
        width,
        measure: wide,
    };
    let fields = status::Fields::default();
    let bar = status::lines(&fields, status::Held::Editing, None, room, 40);
    let mut surface = Surface::new();
    surface.take(Input::Draft {
        text: text.into(),
        cursor,
        pastes: Default::default(),
    });
    let frame = surface.frame(Frame::default(), room, bar, Vec::new(), None);
    let rows: Vec<String> = (frame.live.iter().map(|line: &Line| line.text.as_str()))
        .skip(1)
        .take_while(|row| !row.starts_with('─'))
        .map(str::to_owned)
        .collect();
    (rows, frame.cursor)
}

const PROMPT: &str = "Read the notes of the last run, tell me what is still open in them, \
and then move what is left over to a new session with a short plan.";

#[test]
fn golden_prompt_at_80_columns() {
    let (rows, cursor) = golden(80, PROMPT, PROMPT.len());
    assert_eq!(
        rows,
        [
            "❯ Read the notes of the last run, tell me what is still open in them, and then ",
            "  move what is left over to a new session with a short plan.",
        ]
    );
    assert_eq!(cursor, Some((2, 60)));
}

#[test]
fn golden_prompt_at_40_columns() {
    let at = PROMPT.find("still").unwrap_or_default();
    let (rows, cursor) = golden(40, PROMPT, at);
    assert_eq!(
        rows,
        [
            "❯ Read the notes of the last run, tell ",
            "  me what is still open in them, and ",
            "  then move what is left over to a new ",
            "  session with a short plan.",
        ]
    );
    assert_eq!(cursor, Some((2, 2 + "me what is ".len())));
}

/// What a terminal that joins a cluster draws, as tmux 3.8a does (#1771).
#[test]
fn the_cursor_stands_after_a_cluster_where_the_terminal_draws_its_end() {
    use crate::theme::{ascii_cells, cells};
    let drawn = [
        ("👍🏽", 2),
        ("👨‍💻", 2),
        ("👨‍👩‍👧‍👦", 2),
        ("⚠️", 2),
        ("❤️", 2),
        ("1️⃣", 2),
        ("🇩🇪", 2),
        ("👍", 2),
        ("中", 2),
        ("한", 2),
        ("e\u{301}", 1),
        ("⚠", 1),
        ("☺︎", 1),
        ("●", 1),
    ];
    for (text, wide) in drawn {
        let typed = format!("a{text}x");
        let laid = lay(&typed, typed.len(), 40, cells, &[]);
        assert_eq!(laid.caret, (0, wide + 2), "{text:?}");
        // Three of them on a row that has room for two.
        let row = format!("{text}{text}{text}");
        let laid = lay(&row, 0, wide * 2, cells, &[]);
        assert_eq!(laid.rows, [format!("{text}{text}"), text.to_owned()]);
    }
    // An ASCII stand-in is as wide as what is painted for it.
    let laid = lay("●\u{fe0f}x", 7, 40, ascii_cells, &[]);
    assert_eq!(laid.caret.1, ascii_cells('●') + 1);
}
