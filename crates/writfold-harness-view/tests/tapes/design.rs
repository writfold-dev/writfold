//! The pages of the markdown frames (#948): the answer of
//! `docs/design/commands.md`, as it arrives and at every way a table fits.
// Shared test helper module imported by both `golden` and `frame_check`.
#![allow(dead_code)]
use super::{MAIN, main_agent, prompt, text};
use writfold_harness_view::cells::{Draw, Measure, Room};
use writfold_harness_view::tape::{Step, ascii_cells, play, render_lines};

const ANSWER: &str = include_str!("answer.md");

/// Three moments of the answer: an open mark, a quote and an open fence,
/// and a table that has not ended.
const MOMENTS: [&str; 3] = [
    "# Why Auto still asks you ✅\n\n`Shift+Tab` switches between **Auto** and **Conf",
    "# Why Auto still asks you ✅\n\n> An approval is held for one call, for one command line in this session,\n\n```toml\n[publish]",
    "| Operation | Auto | Confirm | Held approvals |\n|---|---|---|---:|\n| Reading files | automatic | automatic | – |\n| Editing fi",
];

/// Right and centred columns, and a wide character in a cell.
const TABLE: &str = "| Check | State | What it found | Rows |\n|---|:-:|---|--:|\n| `fmt` | ✅ | nothing | 0 |\n| `clippy` | ✅ done | one warning in a test that is long since gone | 14 |\n| supercalifragilistic | | | 3 |";

/// One cell for a character, two for the emoji the answer holds.
fn measure(letter: char) -> usize {
    if letter == '✅' { 2 } else { 1 }
}

fn ascii_measure(letter: char) -> usize {
    if letter == '✅' {
        2
    } else {
        ascii_cells(letter)
    }
}

/// `closed`: the answer has ended.
fn page(title: &str, answer: &str, width: usize, how: (Draw, bool, bool)) -> String {
    let (draw, ascii, closed) = how;
    let measure: Measure = if ascii { ascii_measure } else { measure };
    let mut tape: Vec<Step> = vec![main_agent(), prompt("why?"), text(MAIN, answer)];
    if closed {
        tape.push(prompt("thanks"));
    }
    let room = Room {
        width,
        measure,
        draw,
    };
    render_lines(title, &play(&tape, room).pager, ascii)
}

/// Each golden file's name and what it holds.
pub fn pages() -> Vec<(&'static str, String)> {
    let full = (Draw::Full, false, true);
    let marks = (Draw::Marks, true, true);
    let design = [
        page("80", ANSWER, 80, full),
        page("60", ANSWER, 60, full),
        page("ascii", ANSWER, 80, marks),
    ];
    let stream: Vec<String> = (MOMENTS.iter())
        .map(|moment| page("80", moment, 80, (Draw::Full, false, false)))
        .collect();
    let tables = [
        page("natural", TABLE, 100, full),
        page("shared", TABLE, 48, full),
        page("as written", TABLE, 34, full),
        page("ascii", TABLE, 48, marks),
    ];
    vec![
        ("markdown_design", design.concat()),
        ("markdown_streaming", stream.concat()),
        ("markdown_tables", tables.concat()),
    ]
}
