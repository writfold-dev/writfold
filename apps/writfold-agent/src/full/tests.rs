use super::*;
use writfold_harness_view::cells::{Draw, Room};

fn wide(letter: char) -> usize {
    if letter == '界' { 2 } else { 1 }
}

fn lines(rows: &[&str]) -> Vec<Line> {
    rows.iter()
        .map(|row| Line::new(Tone::Plain, *row))
        .collect()
}

/// Ten kept rows, a chrome of two, and a screen of six: four are shown.
fn ten() -> Full {
    let mut full = Full::default();
    let rows: Vec<String> = (0..10).map(|n| format!("row {n}")).collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    full.set(lines(&rows), Vec::new(), lines(&["❯ ", "bar"]), 6);
    full
}

fn seen(full: &Full) -> Vec<String> {
    (full.view(wide).into_iter())
        .map(|row| row.line.map(|line| line.text).unwrap_or_default())
        .collect()
}

#[test]
fn the_prompt_is_on_the_last_rows_and_the_end_is_followed() {
    let mut full = ten();
    let want = ["row 6", "row 7", "row 8", "row 9", "❯ ", "bar"];
    assert_eq!(seen(&full), want);
    full.set(
        lines(&["row 10"]),
        lines(&["open"]),
        lines(&["❯ ", "bar"]),
        6,
    );
    assert_eq!(seen(&full)[2..], ["row 10", "open", "❯ ", "bar"]);
    let mut short = Full::default();
    short.set(lines(&["one"]), Vec::new(), lines(&["❯ "]), 4);
    assert_eq!(seen(&short), ["", "", "one", "❯ "]);
}

#[test]
fn a_window_that_was_moved_stays_and_counts_what_is_new() {
    let mut full = ten();
    full.moved(Move::Up(WHEEL));
    assert_eq!(seen(&full)[..3], ["row 3", "row 4", "row 5"]);
    assert!(!full.follows());
    full.set(lines(&["a", "b"]), Vec::new(), lines(&["❯ ", "bar"]), 6);
    let now = seen(&full);
    assert_eq!(now[..3], ["row 3", "row 4", "row 5"], "it does not jump");
    assert!(now[3].contains("2 new rows"), "{now:?}");
    full.moved(Move::HalfDown);
    full.moved(Move::Down(100));
    assert!(full.follows());
    assert_eq!(seen(&full)[3], "b");
    full.moved(Move::Top);
    assert_eq!(seen(&full)[0], "row 0");
    full.moved(Move::End);
    assert!(full.follows());
}

#[test]
fn every_height_gives_that_many_rows() {
    for height in 1..12 {
        let mut full = ten();
        full.set(Vec::new(), Vec::new(), lines(&["❯ ", "bar"]), height);
        assert_eq!(full.view(wide).len(), height);
        full.moved(Move::HalfUp);
        assert_eq!(full.view(wide).len(), height);
    }
}

#[test]
fn a_drag_selects_text_in_either_direction_and_keeps_it_while_rows_arrive() {
    let mut full = ten();
    assert!(full.press((1, 4), Unit::Cell));
    assert_eq!(full.text(wide), None, "a press alone selects nothing");
    full.drag((2, 2));
    assert_eq!(full.text(wide).as_deref(), Some("7\nrow"));
    full.set(lines(&["more"; 3]), Vec::new(), lines(&["❯ ", "bar"]), 6);
    assert_eq!(full.text(wide).as_deref(), Some("7\nrow"));
    let mut back = ten();
    back.press((2, 2), Unit::Cell);
    back.drag((1, 4));
    assert_eq!(back.text(wide).as_deref(), Some("7\nrow"));
    assert!(back.unpick() && back.text(wide).is_none());
    assert!(
        !back.press((5, 0), Unit::Cell),
        "the chrome is not transcript"
    );
}

#[test]
fn a_drag_past_the_top_takes_the_window_along() {
    let mut full = ten();
    full.press((1, 0), Unit::Cell);
    full.drag((0, 0));
    full.drag((0, 0));
    assert_eq!(seen(&full)[0], "row 4");
    assert!(
        full.text(wide)
            .is_some_and(|text| text.starts_with("row 4\nrow 5"))
    );
}

#[test]
fn a_copy_leaves_the_margin_and_keeps_the_texts_own_indent() {
    let mut full = Full::default();
    let rows: Vec<Line> = (lines(&["  fn a() {", "      b();", "  }"]).into_iter())
        .map(|row| row.laid(2, writfold_harness_view::line::Join::Break))
        .collect();
    full.set(rows, Vec::new(), lines(&["❯ "]), 4);
    full.press((0, 2), Unit::Cell);
    full.drag((2, 2));
    assert_eq!(full.text(wide).as_deref(), Some("fn a() {\n    b();\n}"));
}

#[test]
fn a_double_press_takes_a_word_and_a_triple_a_line() {
    let mut full = Full::default();
    let text = "see (src/a-b.rs:12), 界界 end  ";
    full.set(lines(&[text]), Vec::new(), lines(&["❯ "]), 2);
    for (cell, want) in [(8, "src/a-b.rs:12"), (4, "("), (22, "界界"), (27, "end")] {
        full.press((0, cell), Unit::Word);
        assert_eq!(full.text(wide).as_deref(), Some(want), "cell {cell}");
    }
    full.press((0, 0), Unit::Line);
    // A row's own spaces are the text's: a row is never padded.
    assert_eq!(full.text(wide).as_deref(), Some(text));
}

/// A drag over the model's markdown copies what is drawn (#948): code
/// without its ticks and a table's grid; a quote's bar is left out.
#[test]
fn a_drag_over_drawn_markdown_copies_the_drawn_text() {
    use writfold_harness_view::{layout, markdown};
    let room = Room {
        width: 40,
        measure: wide,
        draw: Draw::Full,
    };
    let text = "Run `ls`:\n\n| a | b |\n|---|---|\n| `c` | d |\n\n> quoted *here*";
    let laid = markdown::rows(text, markdown::Resume::default(), true, true, room);
    let drawn: Vec<Line> = (laid.iter().enumerate())
        .map(|(index, row)| layout::text_line(index, &row.line))
        .collect();
    let rows = drawn.len();
    let mut full = Full::default();
    full.set(drawn, Vec::new(), Vec::new(), rows);
    assert!(full.press((0, 2), Unit::Cell));
    full.drag((rows - 1, 39));
    let want = "Run ls:\n\na │ b\n──┼──\nc │ d\n\nquoted here";
    assert_eq!(full.text(wide).as_deref(), Some(want));
}

/// The rows of the screen, the selected cells between `[` and `]`.
fn marked(full: &Full) -> Vec<String> {
    (full.view(wide).into_iter())
        .map(|row| {
            let text = row.line.map(|line| line.text).unwrap_or_default();
            let Some(cells) = row.picked else {
                return text;
            };
            let part = |range| crate::select::slice(&text, &range, wide);
            format!(
                "{}[{}]{}",
                part(0..cells.start),
                part(cells.clone()),
                part(cells.end..1_000)
            )
        })
        .collect()
}

/// Golden frames: a selection while it is made across a code block, at 100
/// and 60 columns. The gutters are not reversed, and a code line that goes
/// on behind its gutter is one line of the copy.
#[test]
fn a_selection_across_a_code_block() {
    use writfold_harness_view::{layout, markdown, status};
    let text = "The default is set in `src/config.rs`:\n\n```rust\nlet limit = self\n    \
                .timeout_ms\n    .map(Duration::from_millis)\n    .unwrap_or(DEFAULT) // five \
                milliseconds, as the config file says it\n```";
    for (width, want) in [(100, FRAME_100), (60, FRAME_60)] {
        let room = Room {
            width,
            measure: wide,
            draw: Draw::Full,
        };
        let laid = markdown::rows(text, markdown::Resume::default(), true, true, room);
        let drawn: Vec<Line> = (laid.iter().enumerate())
            .map(|(index, row)| layout::text_line(index, &row.line))
            .collect();
        let height = drawn.len() + 1;
        let mut full = Full::default();
        full.set(drawn, Vec::new(), lines(&["❯ "]), height);
        assert!(full.press((3, 0), Unit::Cell));
        full.drag((height - 2, 99));
        let copy = full.text(wide).unwrap_or_default();
        let picked = status::Picked::of(&copy);
        let selecting = status::Copying::Selecting(picked);
        let mut frame = marked(&full);
        frame.push(status::copy_row(&selecting, ("╰─ ", None), room).text);
        assert_eq!(frame.join("\n"), want, "at {width}");
        assert_eq!(
            copy,
            "let limit = self\n    .timeout_ms\n    .map(Duration::from_millis)\n    \
             .unwrap_or(DEFAULT) // five milliseconds, as the config file says it"
        );
    }
}

/// Without colour a selection is still reversed, and drawn in the ASCII of
/// the rows under it.
#[test]
fn a_selection_without_colour_is_reversed() {
    let mut page = Page::new(3, wide);
    page.paint(
        Frame {
            commit: lines(&["│ one"]),
            live: lines(&["❯ "]),
            fixed: 1,
            cursor: None,
        },
        &Theme::new(crate::theme::Depth::None, true),
        true,
    );
    page.text.press((1, 0), Unit::Line);
    let out = page.paint(
        Frame {
            commit: Vec::new(),
            live: lines(&["❯ "]),
            fixed: 1,
            cursor: None,
        },
        &Theme::new(crate::theme::Depth::None, true),
        true,
    );
    assert!(out.contains("\x1b[1G\x1b[7m| one\x1b[0m"), "{out:?}");
}

const FRAME_100: &str = "\
▸ The default is set in src/config.rs:
  
  rust
  │ [let limit = self]
  │ [    .timeout_ms]
  │ [    .map(Duration::from_millis)]
  │ [    .unwrap_or(DEFAULT) // five milliseconds, as the config file says it]
❯ 
╰─ » selecting · 4 lines, 134 characters · let go to copy · esc drops it";

const FRAME_60: &str = "\
▸ The default is set in src/config.rs:
  
  rust
  │ [let limit = self]
  │ [    .timeout_ms]
  │ [    .map(Duration::from_millis)]
  │ [    .unwrap_or(DEFAULT) // five milliseconds, as the confi]
  ┆ [g file says it]
❯ 
╰─ » selecting · 4 lines, 134 characters · let go to copy";

fn resize_scene() -> writfold_harness_view::scene::Scene {
    use writfold_harness::event::View;
    use writfold_harness::id::AgentId;
    use writfold_harness_view::scene::Scene;

    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    for i in 0..18 {
        scene.apply(&View::Prompt {
            agent: AgentId::MAIN,
            text: format!(
                "prompt number {i} with several words so wrapping changes at narrow widths"
            ),
            places: Vec::new(),
            blocks: Vec::new(),
        });
        scene.apply(&View::Text {
            agent: AgentId::MAIN,
            text: format!(
                "answer number {i}: alpha beta gamma delta epsilon zeta eta theta iota kappa lambda"
            ),
        });
    }
    scene
}

/// #1798: Full-screen scroll anchor and active selection survive terminal width
/// resizes (`120 -> 60 -> 120` and `80 -> 40 -> 100`), copying byte-identical
/// text before and after; a view following the end stays following.
#[test]
fn scroll_anchor_and_selection_survive_width_resizes() -> Result<(), String> {
    use writfold_harness_view::live::Composer;

    let scene = resize_scene();
    let mut composer = Composer::default();
    let mut page = Page::new(14, wide);
    let theme = Theme::new(crate::theme::Depth::None, false);
    let render = |page: &mut Page, composer: &mut Composer, width: usize, keep: bool| {
        let room = Room {
            width,
            measure: wide,
            draw: Draw::Full,
        };
        if keep {
            let saved =
                page.capture_for_resize(&|i| composer.open_row(i), &|i| composer.open_meta(i));
            page.forget_keeping_place(saved);
            *composer = Composer::default();
        }
        let (commit, commit_meta, open_len) = composer.prepare_open_with_meta(&scene, room);
        let frame = Frame {
            commit,
            live: lines(&["❯ "]),
            fixed: 1,
            cursor: None,
        };
        page.paint_indexed_with_meta(
            frame,
            commit_meta,
            open_len,
            &|i| composer.open_row(i),
            &|i| composer.open_meta(i),
            &theme,
            false,
        )
        .1
    };

    // Start at 120 cols following the end: resize keeps following the end.
    assert!(!render(&mut page, &mut composer, 120, false));
    assert!(page.text.follows());
    assert!(!render(&mut page, &mut composer, 60, true));
    assert!(page.text.follows());
    assert!(!render(&mut page, &mut composer, 120, true));
    assert!(page.text.follows());

    // Scroll up to an earlier block and select text across rows.
    page.scroll(Move::Up(12));
    assert!(!page.text.follows());
    let top_before = page
        .top_place(&|i| composer.open_meta(i))
        .ok_or("top place before resize")?;
    assert!(page.text.press((2, 4), Unit::Cell));
    page.text.drag((4, 34));
    let copy_before = page
        .picked_with_meta(&|i| composer.open_row(i), &|i| composer.open_meta(i))
        .ok_or("selection before resize")?;
    assert!(!copy_before.is_empty());

    // Resize 120 -> 60 -> 120 -> 40 -> 100: top anchor does not jump to end
    // and selection stays on the exact same bytes.
    for width in [60, 120, 40, 100] {
        assert!(
            !render(&mut page, &mut composer, width, true),
            "dropped at {width}"
        );
        assert!(!page.text.follows(), "jumped to end at {width}");
        let top_now = page
            .top_place(&|i| composer.open_meta(i))
            .ok_or_else(|| format!("top place at {width}"))?;
        assert_eq!(
            top_now.block, top_before.block,
            "anchor block shifted at {width}"
        );
        let copy_now = page
            .picked_with_meta(&|i| composer.open_row(i), &|i| composer.open_meta(i))
            .ok_or_else(|| format!("selection survived at {width}"))?;
        assert_eq!(copy_now, copy_before, "selected bytes changed at {width}");
    }
    Ok(())
}

/// #1798: Selecting a double-width glyph (`界`) snaps cell borders to whole
/// glyphs and copies the full character cleanly.
#[test]
fn wide_glyph_selection_snaps_to_whole_character() {
    let mut full = Full::default();
    full.set(lines(&["a界b"]), Vec::new(), Vec::new(), 4);
    // 'a' is cell 0, '界' is cells 1..3, 'b' is cell 3.
    // Dragging starting inside cell 2 (second half of '界') still selects '界'.
    assert!(full.press((3, 2), Unit::Cell));
    full.drag((3, 3));
    assert_eq!(full.text(wide).as_deref(), Some("界b"));
}
