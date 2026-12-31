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
    let home_refusal = wrong_home_pages();
    let other_run = other_run_pages();
    vec![
        ("markdown_design", design.concat()),
        ("markdown_streaming", stream.concat()),
        ("markdown_tables", tables.concat()),
        ("start_home_refusal", home_refusal),
        ("start_other_run", other_run),
    ]
}

fn wrong_home_pages() -> String {
    use writfold_harness_view::scene::wrong::{ProjectRow, WrongKind, WrongScreen, paint};
    let screen = WrongScreen {
        version: "0.7.0".into(),
        kind: Some(WrongKind::Home),
        here: "/home/u".into(),
        next_cmd:
            "choose a project below, or leave and start inside one: cd ~/work/harbor && writfold"
                .into(),
        input: String::new(),
        rows: vec![
            ProjectRow {
                folder: "~/work/harbor".into(),
                branch: Some("fix/timeout-default".into()),
                date: Some("21 Dec 14:02".into()),
                prompt: Some("Restore the 5 ms default in config.rs".into()),
                off_reason: None,
            },
            ProjectRow {
                folder: "~/work/old-gateway".into(),
                off_reason: Some("the folder is gone".into()),
                ..ProjectRow::default()
            },
        ],
        more: 3,
        focus: 0,
        path_mode: false,
        note: None,
        place_label: "~".into(),
    };
    let mut out = String::new();
    for (title, width, ascii) in [("100", 100, false), ("60", 60, false), ("ascii", 100, true)] {
        let room = Room {
            width,
            measure: if ascii { ascii_cells } else { measure },
            draw: if ascii { Draw::Marks } else { Draw::Full },
        };
        out.push_str(&render_lines(title, &paint(&screen, room, 24), ascii));
    }
    out
}

fn other_run_pages() -> String {
    use writfold_harness_view::open_box::OtherRunBox;
    let mut box_ = OtherRunBox::default();
    box_.run_id = "run-20261221-timeout".into();
    box_.title = "Restore the 5 ms default".into();
    box_.step = Some("step 2 of 4, fix".into());
    box_.about_folder = "~/work/harbor".into();
    box_.about_branch = Some("fix/timeout-default".into());
    box_.here_folder = "~/work/harbor-docs".into();
    box_.here_branch = Some("main".into());
    let mut out = String::new();
    for (title, width, ascii) in [("100", 100, false), ("60", 60, false), ("ascii", 100, true)] {
        let room = Room {
            width,
            measure: if ascii { ascii_cells } else { measure },
            draw: if ascii { Draw::Marks } else { Draw::Full },
        };
        out.push_str(&render_lines(title, &box_.paint(room, true).lines, ascii));
    }
    out
}
