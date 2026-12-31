use super::*;
use writfold_harness::{
    event::View,
    id::{AgentId, CallId},
};
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::{
    layout::{self},
    line::Tone,
    result,
    scene::{Block, BlockKind},
    tab::{self, shown},
    transcript::transcript,
};

fn measure(letter: char) -> usize {
    if letter == '界' { 2 } else { 1 }
}

fn room(width: usize) -> Room {
    Room {
        width,
        measure,
        draw: Draw::Full,
    }
}

fn block(kind: BlockKind, head: &str, body: &str) -> Block {
    Block {
        agent: writfold_harness::id::AgentId::MAIN,
        kind,
        call: None,
        head: head.to_owned(),
        body: body.to_owned(),
        tail: String::new(),
        places: Vec::new(),
        named: Vec::new(),
        did: Vec::new(),
        failed: false,
        refusal: None,
        answer: None,
        facts: Vec::new(),
        open: false,
        rev: 0,
        lines: body.lines().count(),
        ran: None,
        live: false,
        colour: Default::default(),
        paste: None,
    }
}

/// Everything from the first row to the last, as a drag over it all copies.
fn all(rows: &[Line]) -> String {
    let mut picked = Selection::at(Spot { row: 0, cell: 0 }, Unit::Cell);
    picked.reach(Spot {
        row: rows.len().saturating_sub(1),
        cell: 10_000,
    });
    picked
        .text(|index| rows.get(index), measure)
        .unwrap_or_default()
}

/// A small deterministic source of numbers.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(most).unwrap_or(1)).unwrap_or(0)
    }

    /// Lines of words, no mark of markdown's among them.
    fn lines(&mut self, indented: bool) -> Vec<String> {
        let letters = ['a', 'b', 'é', '界', 'x', '1', '('];
        (0..=self.below(4))
            .map(|_| {
                let mut line = if indented {
                    " ".repeat(self.below(5))
                } else {
                    String::new()
                };
                for word in 0..=self.below(8) {
                    if word > 0 {
                        line.push(' ');
                    }
                    for _ in 0..=self.below(12) {
                        line.push(letters[self.below(letters.len())]);
                    }
                }
                if indented {
                    line.push_str(&" ".repeat(self.below(3)));
                }
                line
            })
            .collect()
    }
}

/// For any text and width, selecting every row of a block copies the
/// block's text with its own line ends and no others: a fenced block, a
/// paragraph, a quote and a result. Mutant: a newline at each wrap.
#[test]
fn wrapping_is_undone() {
    let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
    for _ in 0..600 {
        let width = 8 + numbers.below(40);
        let code = numbers.lines(true).join("\n");
        let fenced = format!("```\n{code}\n```");
        let rows = layout::lines(&block(BlockKind::Text, "", &fenced), room(width));
        assert_eq!(all(&rows), code.trim_end_matches('\n'), "code at {width}");
        let prose = numbers.lines(false);
        let text = prose.join("\n");
        let rows = layout::lines(&block(BlockKind::Text, "", &text), room(width));
        assert_eq!(all(&rows), text, "prose at {width}");
        let quoted: Vec<String> = prose.iter().map(|line| format!("> {line}")).collect();
        let quoted = block(BlockKind::Text, "", &quoted.join("\n"));
        assert_eq!(all(&layout::lines(&quoted, room(width))), text, "quote");
        // A result's rows, under the head.
        let call = block(BlockKind::Call, "Run(x)", &text);
        let rows = layout::receipted(&call, room(width));
        assert_eq!(all(&rows[1..]), text, "result at {width}");
    }
}

/// No gutter the layout added is in a copy, for any scene's blocks and any
/// selection. Mutant: the code gutter kept.
#[test]
fn a_copy_holds_no_chrome() {
    let mut numbers = Numbers(0x2545_f491_4f6c_dd1d);
    let text = "# Head\nwords words words words\n- item item item item item\n\
                > quoted quoted quoted quoted\n```sh\nlong long long long long\n  in\n```\n\
                `code` and [a link](https://example.org/a)";
    let mut scene = writfold_harness_view::scene::Scene::default();
    scene.blocks = vec![
        block(BlockKind::Prompt, "ask ask ask ask ask ask", ""),
        block(BlockKind::Text, "", text),
        block(
            BlockKind::Call,
            "Read(src/a.rs) and more and more",
            "one two\nthree",
        ),
        block(BlockKind::Host, "cut the context", "kept kept kept kept"),
        block(BlockKind::Notice, "noted noted noted noted", ""),
    ];
    let mut child = block(BlockKind::Text, "", text);
    child.agent = writfold_harness::id::AgentId(1);
    scene.blocks.push(child);
    for width in [12, 24, 60, 100] {
        let rows = transcript(&scene, room(width), None);
        let whole = all(&rows);
        for gutter in ['●', '◆', '❯', '⎿', '│', '┆', '▎', '·'] {
            assert!(!whole.contains(gutter), "{gutter} at {width}: {whole}");
        }
        assert!(!whole.contains("agent"), "a child's name: {whole}");
        for _ in 0..400 {
            let mut spot = || Spot {
                row: numbers.below(rows.len()),
                cell: numbers.below(width),
            };
            let (from, to) = (spot(), spot());
            let unit = [Unit::Cell, Unit::Word, Unit::Line][numbers.below(3)];
            let mut picked = Selection::at(from, unit);
            picked.reach(to);
            let copy = picked
                .text(|index| rows.get(index), measure)
                .unwrap_or_default();
            assert!(
                !copy.contains(['●', '◆', '❯', '⎿', '│', '┆', '▎', '·']),
                "{copy:?} at {width}"
            );
        }
    }
}

#[test]
fn a_diff_keeps_its_number_and_a_heading_keeps_no_rule() {
    let mut rows = Vec::new();
    result::diff_rows(
        &mut rows,
        "92 - a long line of code that wraps here",
        room(30),
    );
    assert_eq!(all(&rows), "92 - a long line of code that wraps here");
    let text = block(BlockKind::Text, "", "one\n# Title\ntwo");
    assert_eq!(all(&layout::lines(&text, room(40))), "one\nTitle\ntwo");
}

/// An end that reaches only a gutter takes no line, a press that did not
/// move takes nothing, and the gutter is not reversed.
#[test]
fn the_gutter_is_not_selected() {
    let rows = [
        Line::new(Tone::Plain, "│ one").laid(4, Join::Break),
        Line::new(Tone::Plain, "│ two").laid(4, Join::Break),
    ];
    let row = |index: usize| rows.get(index);
    let still = Selection::at(Spot { row: 0, cell: 3 }, Unit::Cell);
    assert_eq!(still.text(row, measure), None);
    let mut picked = Selection::at(Spot { row: 0, cell: 0 }, Unit::Cell);
    picked.reach(Spot { row: 1, cell: 1 });
    assert_eq!(picked.text(row, measure).as_deref(), Some("one"));
    assert_eq!(picked.cells(0, &rows[0], measure), Some(2..5));
}

#[test]
fn a_pane_scrolls_past_its_first_and_last_rows() {
    let rows: Vec<Line> = (0..9)
        .map(|n| Line::new(Tone::Plain, format!("row {n}")))
        .collect();
    let mut pane = Pane::default();
    pane.painted(rows, (1, 3), 3);
    assert!(!pane.press((0, 0), Unit::Cell), "above the rows");
    assert!(!pane.press((4, 0), Unit::Cell), "under them");
    assert!(pane.press((2, 4), Unit::Cell));
    pane.drag((4, 4), |up| {
        assert!(!up);
        4
    });
    assert_eq!(pane.text(measure).as_deref(), Some("4\nrow 5\nrow 6"));
    pane.drag((0, 0), |up| {
        assert!(up);
        2
    });
    assert_eq!(pane.text(measure).as_deref(), Some("row 2\nrow 3\nrow 4"));
    assert!(pane.unpick() && !pane.unpick());
}

/// A folded head copies as its first line: the row that counts the rest is
/// the layout's own (#1310). Mutant: the count row joined as a line.
#[test]
fn a_copy_of_a_folded_head_has_no_count_row() {
    let mut scene = writfold_harness_view::scene::Scene::default();
    scene.apply(&writfold_harness::event::View::CallStarted {
        agent: writfold_harness::id::AgentId::MAIN,
        call: writfold_harness::id::CallId(1),
        tool: "run".into(),
        subject: "cd site && python3 - <<'PY'\nprint(1)\nPY".into(),
    });
    for block in &scene.blocks {
        let rows = layout::lines(block, room(80));
        assert_eq!(rows.len(), 2);
        assert_eq!(all(&rows), "Run(cd site && python3 - <<'PY')");
        // In the pager the command copies as it was written.
        let whole = all(&layout::expanded(block, room(80)));
        assert!(whole.ends_with("print(1)\nPY)"), "{whole:?}");
    }
}

/// The rows of the transcript after these views, as the pager has them.
fn rows_of(views: &[View], width: usize) -> Vec<Line> {
    let mut scene = writfold_harness_view::scene::Scene::default();
    for view in views {
        scene.apply(view);
    }
    (scene.blocks.iter())
        .flat_map(|block| layout::expanded(block, room(width)))
        .collect()
}

/// A code block and a command's output copied over several widths give the
/// tabs back, leading and inner, also where a row was cut inside one; a part
/// of a tab gives spaces; and no row painted holds anything but spaces for
/// it (#1325). Mutant: the cells of a tab copied as they are drawn.
#[test]
fn a_copy_gives_back_the_tabs_it_covers_whole() {
    let code = "all:\n\tcc -o out main.c\n\t\tprintf\t\"done\"";
    let reply = View::Text {
        agent: AgentId::MAIN,
        text: format!("```make\n{code}\n```"),
    };
    let ran = View::CallStarted {
        agent: AgentId::MAIN,
        call: CallId(1),
        tool: "run".into(),
        subject: "cat Makefile".into(),
    };
    let printed = View::CallOutput {
        call: CallId(1),
        chunk: format!("{code}\n"),
    };
    // The real measure counts a tab's cell as one.
    for letter in ['\u{fdd0}', '\u{fdd3}'] {
        assert_eq!(unicode_width::UnicodeWidthChar::width(letter), Some(1));
    }
    for width in [10, 13, 17, 80] {
        let rows = rows_of(std::slice::from_ref(&reply), width);
        assert_eq!(all(&rows), format!("make\n{code}"), "code at {width}");
        assert!(rows.iter().all(|row| !shown(&row.text).contains(tab::cell)));
    }
    for width in [30, 80] {
        let rows = rows_of(&[ran.clone(), printed.clone()], width);
        let copied = all(&rows[1..]);
        assert!(copied.starts_with(code), "output at {width}: {copied:?}");
    }
    // Two cells of the leading tab, then all of it and two letters.
    let rows = rows_of(std::slice::from_ref(&reply), 80);
    let at = rows.iter().position(|row| row.text.ends_with("main.c"));
    let at = at.unwrap_or(0);
    let gutter = rows[at].text[..rows[at].chrome].chars().count();
    let part = |from: usize, to: usize| {
        let spot = |cell: usize| Spot {
            row: at,
            cell: gutter + cell,
        };
        let mut picked = Selection::at(spot(from), Unit::Cell);
        picked.reach(spot(to));
        picked.text(|index| rows.get(index), measure)
    };
    assert_eq!(part(2, 5).as_deref(), Some("  cc"));
    assert_eq!(part(0, 5).as_deref(), Some("\tcc"));
}
