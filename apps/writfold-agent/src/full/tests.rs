use super::*;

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
    let rows = lines(&["  fn a() {", "      b();", "  }"]);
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
    assert_eq!(full.text(wide).as_deref(), Some(text.trim_end()));
}

/// A drag over the model's markdown copies what is drawn (#948): code
/// without its ticks, a table's grid and a quote's bar.
#[test]
fn a_drag_over_drawn_markdown_copies_the_drawn_text() {
    use writfold_harness_view::{layout, markdown};
    let room = layout::Room {
        width: 40,
        measure: wide,
        draw: markdown::Draw::Full,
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
    let want = "Run ls:\n\na │ b\n──┼──\nc │ d\n\n▎ quoted here";
    assert_eq!(full.text(wide).as_deref(), Some(want));
}
