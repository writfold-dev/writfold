//! The word of a folded paste on the prompt's rows (#1464), and P9: it is on
//! one row and within the width at every width.
use crate::{edge::Input, editor::Draft, surface::Surface, theme::cells};
use writfold_harness_view::{layout::Room, line::Line, markdown::Draw};

fn room(width: usize) -> Room {
    Room {
        draw: Draw::Full,
        width,
        measure: cells,
    }
}

/// `text` typed and `paste` pasted after it, then `after`, as the surface
/// has them.
fn surface(text: &str, paste: &str, after: &str, fill: bool) -> Surface {
    let mut draft = Draft::default();
    let mut surface = Surface::new();
    let ok =
        draft.insert(text).is_ok() && draft.paste(paste).is_ok() && draft.insert(after).is_ok();
    if ok {
        surface.take(Input::Draft {
            text: draft.text().to_owned(),
            cursor: draft.before().len(),
        });
        surface.set_pastes(draft.pastes());
        surface.set_fill(fill);
    }
    surface
}

/// The prompt's rows, between its rules.
fn rows(surface: &Surface, width: usize) -> Vec<String> {
    let (rows, _) = surface.chrome(room(width), Vec::new(), Vec::new(), None);
    let text = |line: &Line| line.text.trim_end().to_owned();
    (rows.iter().skip(1))
        .map(text)
        .take_while(|row| !row.starts_with('─'))
        .collect()
}

fn log(lines: usize) -> String {
    "2026-12-25 INFO loader: one batch\n".repeat(lines)
}

const ASKS: &str = "Why does the run stop at the second batch? ";

#[test]
fn a_paste_is_one_word_of_the_sentence_and_goes_to_the_next_row_whole() {
    let one = surface(ASKS, &log(180), " Nobody else.", true);
    assert_eq!(
        rows(&one, 119),
        ["❯ Why does the run stop at the second batch?  paste 1 · 180 lines  Nobody else."]
    );
    assert_eq!(
        rows(&one, 60),
        [
            "❯ Why does the run stop at the second batch?",
            "   paste 1 · 180 lines  Nobody else."
        ]
    );
    assert_eq!(
        rows(&surface("", &log(180), "", true), 40),
        ["❯  paste 1 · 180"]
    );
}

#[test]
fn without_a_fill_it_stands_in_brackets_and_says_what_is_in_it() {
    let one = surface("see", &log(1_200), "", false);
    assert_eq!(rows(&one, 80), ["❯ see[paste 1 - 1,200 lines]"]);
    let long = surface("", &"é".repeat(2_000), "", false);
    assert_eq!(rows(&long, 80), ["❯ [paste 1 - 2,000 characters]"]);
    let odd = surface("", &format!("{}\u{1b}[31m", log(7)), "", false);
    assert_eq!(rows(&odd, 80), ["❯ [! paste 1 - 8 lines]"]);
}

#[test]
fn the_word_is_on_one_row_and_within_every_width() {
    for (lines, fill) in [(7, true), (180, false), (7_000, true), (7_000, false)] {
        let one = surface("ask about ", &log(lines), " now", fill);
        for width in 8..=200 {
            let rows = rows(&one, width);
            let within = (rows.iter()).all(|row| row.chars().map(cells).sum::<usize>() <= width);
            debug_assert!(within, "{width}: {rows:?}");
            // Its two ends, on one row: the number is the last thing to go.
            let whole = rows.iter().filter(|row| row.contains('1')).count();
            debug_assert!(whole >= 1, "{width}: {rows:?}");
            let split = !fill
                && (rows.iter()).any(|row| row.matches('[').count() != row.matches(']').count());
            debug_assert!(!split, "{width}: {rows:?}");
        }
    }
}
