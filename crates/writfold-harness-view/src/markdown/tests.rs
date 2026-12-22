//! The frames of the RFC, and what holds for any text: no row is too wide,
//! nothing is dropped, and what is on screen stays as text arrives. The
//! last is `cache::tests`' property, over the pieces of [`PIECES`].
use super::*;

fn one(_: char) -> usize {
    1
}

fn wide(letter: char) -> usize {
    if letter == '界' { 2 } else { 1 }
}

fn room(width: usize, draw: Draw) -> Room {
    Room {
        width,
        measure: one,
        draw,
    }
}

/// The rows of a whole text; bold text stands between `<` and `>`, faint
/// between `(` and `)`.
fn drawn(text: &str, width: usize, draw: Draw) -> Vec<String> {
    (rows(text, Resume::default(), true, true, room(width, draw)).iter())
        .map(|row| {
            (row.line.runs())
                .map(|(tone, text)| match tone {
                    Tone::Strong => format!("<{text}>"),
                    Tone::Faint => format!("({text})"),
                    _ => text.to_owned(),
                })
                .collect()
        })
        .collect()
}

/// What a model writes, whole and in halves.
pub(crate) const PIECES: [&str; 34] = [
    "**",
    "*",
    "`",
    "``",
    "```",
    "```sh\n",
    "\n```\n",
    "~~~\n",
    "# ",
    "\n## A ",
    "- ",
    "\n- ",
    "\n   * ",
    "\n2. ",
    "| a | b |",
    "\n|---|---|\n",
    "\n| x | `y|z` |",
    "|",
    "\n",
    "\n\n",
    "\n\n\n",
    " ",
    "  ",
    "a",
    "word ",
    "**bold** ",
    "`code` ",
    "**a `b` c**",
    "\t",
    "界",
    "界界 ",
    ". ",
    "supercalifragilistic",
    "\\|",
];

/// A small deterministic generator.
pub(crate) fn text(seed: u64, count: usize) -> String {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    (0..count)
        .filter_map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            PIECES.get(usize::try_from(state % PIECES.len() as u64).ok()?)
        })
        .copied()
        .collect()
}

#[test]
fn an_answer_is_laid_out_as_the_frames_show() {
    let text = "## What changed\n\n**The sign was wrong** in `book.py`: both added.\n\n1. `balance()` subtracts.\n2. Two tests:\n   * `one`\n\nRun:\n\n```bash\nfor f in *; do\n    echo \"**$f**\"\ndone\n```\nDone.";
    assert_eq!(
        drawn(text, 60, Draw::Full),
        [
            "<What changed>",
            "",
            "<The sign was wrong> in (`)book.py(`): both added.",
            "",
            "1. (`)balance()(`) subtracts.",
            "2. Two tests:",
            "   - (`)one(`)",
            "",
            "Run:",
            "",
            "bash",
            "(│ )for f in *; do",
            "(│ )    echo \"**$f**\"",
            "(│ )done",
            "Done.",
        ]
    );
    let plain = drawn(text, 60, Draw::Marks);
    assert_eq!(plain[0], "## What changed");
    assert_eq!(
        plain[2],
        "**The sign was wrong** in (`)book.py(`): both added."
    );
    let written = drawn(text, 60, Draw::Written);
    assert_eq!(written, text.split('\n').collect::<Vec<_>>());
}

#[test]
fn a_row_too_wide_goes_on_under_its_own_start() {
    assert_eq!(
        drawn("- one two three four", 12, Draw::Full),
        ["- one two", "  three four"]
    );
    assert_eq!(
        drawn("```\nabcdefghij\n```", 8, Draw::Full),
        ["(│ )abcdef", "(┆ )ghij"]
    );
    // Bold goes on in the next row, and its marks take no room.
    assert_eq!(
        drawn("**one two three**", 7, Draw::Full),
        ["<one two>", "<three>"]
    );
}

#[test]
fn a_table_is_aligned_wraps_its_last_column_or_is_as_written() {
    let table = "| Name | What it `does` |\n|:--|---|\n| `a|b` | Splits a row into its cells |\n| **c** | |";
    assert_eq!(
        drawn(table, 60, Draw::Full),
        [
            "<Name>   <What it >(`)<does>(`)",
            "(─────  ───────────────────────────)",
            "(`)a|b(`)  Splits a row into its cells",
            "<c>",
        ]
    );
    assert_eq!(
        drawn(table, 26, Draw::Full),
        [
            "<Name>   <What it >(`)<does>(`)",
            "(─────  ───────────────────)",
            "(`)a|b(`)  Splits a row into",
            "       its cells",
            "<c>",
        ]
    );
    // Too narrow for sixteen cells of the last column: as written.
    let narrow = drawn(table, 20, Draw::Full);
    assert_eq!(narrow[0], "| Name | What it");
    // No `|---|` row, or a row with a cell too many: no table.
    for (text, first) in [
        ("| a | b |\n| c | d |", "| a | b |"),
        ("| a |\n|---|\n| b | c |", "| a |"),
    ] {
        assert_eq!(drawn(text, 60, Draw::Full)[0], first);
    }
}

#[test]
fn what_is_still_open_is_shown_as_written() {
    let open = |text: &str| -> Vec<String> {
        (rows(text, Resume::default(), true, false, room(60, Draw::Full)).iter())
            .map(|row| row.line.text.clone())
            .collect()
    };
    assert_eq!(open("**The sign was wr"), ["**The sign was wr"]);
    assert_eq!(open("**The sign** was"), ["The sign was"]);
    assert_eq!(open("```sh\nls"), ["sh", "│ ls"]);
    assert_eq!(open("| a |\n|---|\n| b |"), ["| a |", "|---|", "| b |"]);
    assert_eq!(open("| a |\n|---|\n| b |\nx"), ["a", "─", "b", "x"]);
}

#[test]
fn what_is_no_markdown_is_left_as_written() {
    for text in [
        "2 * 3 * 4 and snake_case_name and *.rs",
        "a ** b ** c",
        "#hashtag and #[test]",
        "[a link](https://example.com/a_b)",
        "> quoted",
        "-flag --other",
        "3.14 is not an item",
        "-----",
        "<b>html</b>",
    ] {
        assert_eq!(drawn(text, 80, Draw::Full), [text]);
    }
}

/// No row is wider than the room, for any text from twenty cells on.
#[test]
fn no_row_is_wider_than_the_room() {
    for seed in 1..400_u64 {
        let text = text(seed, 60);
        for width in [20, 27, 60] {
            for draw in [Draw::Full, Draw::Marks, Draw::Written] {
                let room = Room {
                    width,
                    measure: wide,
                    draw,
                };
                for row in rows(&text, Resume::default(), true, true, room) {
                    let used: usize = row.line.text.chars().map(wide).sum();
                    assert!(used <= width, "{used} at {width}: {:?}", row.line.text);
                }
            }
        }
    }
}

/// Every letter of the text is in the rows, in order. Letters are what is
/// no mark; the marks themselves may go only where a frame above says so.
#[test]
fn no_letter_is_dropped() {
    let letters = |text: &str| -> String {
        (text.chars())
            .filter(|c| c.is_alphanumeric() || matches!(c, '\\' | '.'))
            .collect()
    };
    for seed in 1..400_u64 {
        let text = text(seed, 60);
        for draw in [Draw::Full, Draw::Marks, Draw::Written] {
            // Wide enough that a table's cells are not parted over rows.
            let laid = rows(&text, Resume::default(), true, true, room(4_000, draw));
            let shown: Vec<&str> = laid.iter().map(|row| row.line.text.as_str()).collect();
            assert_eq!(letters(&shown.join("\n")), letters(&text), "{text:?}");
        }
    }
}
