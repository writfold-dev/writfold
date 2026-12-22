//! The second part of the markdown (#948): each new construct, and what
//! holds for any text about the marks that go.
use super::*;
use crate::{glyph, markdown::inline};

#[test]
fn a_heading_has_its_level() {
    let text = "# One ✅\n## Two\n#### Four";
    assert_eq!(
        drawn(text, 40, Draw::Full),
        ["<One ✅>", "(─────)", "", "<Two>", "", "^Four^"]
    );
    assert_eq!(
        drawn(text, 40, Draw::Marks),
        ["# One ✅", "(-------)", "", "## Two", "", "#### Four"]
    );
}

#[test]
fn code_loses_its_ticks_and_keeps_its_text() {
    assert_eq!(
        drawn("Run `ls *_a_` or `` `x` `` now", 60, Draw::Full),
        ["Run «ls *_a_» or « `x` » now"]
    );
}

#[test]
fn emphasis_is_narrow() {
    assert_eq!(
        drawn("*one* and _two words_, ***all***.", 60, Draw::Full),
        ["/one/ and /two words/, <all>."]
    );
    for text in [
        "snake_case_name",
        "*.py tests/*",
        "a * b * c",
        "__init__",
        "**kwargs",
        "2*3*4",
        "a_b_ and _a_b",
        "* *",
    ] {
        let laid = inline::lay(text, Tone::Plain, Draw::Full);
        let row = laid.wrap(room(60, Draw::Full));
        let row: Vec<_> = row.iter().flat_map(|(_, line)| line.runs()).collect();
        assert_eq!(row, [(Tone::Plain, text)]);
    }
}

#[test]
fn a_quote_stands_behind_its_bars() {
    assert_eq!(
        drawn("> one `two` three\n> > deep\n>", 12, Draw::Full),
        ["(▎) {one }«two»", "(▎) {three}", "(▎) (▎) {deep}", "(▎)"]
    );
    assert_eq!(drawn("> q", 12, Draw::Marks), ["(>) {q}"]);
}

#[test]
fn a_link_shows_its_address_once() {
    assert_eq!(
        drawn("see [the *guide*](docs/a_(b).md).", 60, Draw::Full),
        ["see the /guide/ {docs/a_(b).md}."]
    );
    assert_eq!(
        drawn("[a_b](a_b) [x] [y] (z)", 60, Draw::Full),
        ["a_b [x] [y] (z)"]
    );
    assert_eq!(drawn("[t](u)", 60, Draw::Marks), ["t {u}"]);
}

#[test]
fn a_rule_is_a_row_across() {
    for rule in ["---", "***", "____"] {
        assert_eq!(drawn(rule, 5, Draw::Full), ["(─────)"]);
        assert_eq!(drawn(rule, 5, Draw::Marks), ["(-----)"]);
    }
}

#[test]
fn what_has_not_ended_is_shown_as_written() {
    let open = |text: &str| -> Vec<String> {
        (rows(text, Resume::default(), true, false, room(60, Draw::Full)).iter())
            .map(|row| row.line.text.clone())
            .collect()
    };
    for text in ["`a", "*a", "_a", "[a](u", "---"] {
        assert_eq!(open(text), [text]);
    }
    assert_eq!(open("> a"), ["▎ a"]);
}

/// Lines a model might write, with no newline and no link.
fn line(seed: u64) -> String {
    text(seed, 24).replace('\n', " ").replace("](", "] (")
}

fn shown(line: &str, draw: Draw) -> String {
    let laid = inline::lay(line, Tone::Plain, draw);
    let rows = laid.wrap(room(4_000, draw));
    rows.iter().map(|(_, row)| row.text.as_str()).collect()
}

/// A backtick, `*` or `_` that goes has its partner on its line.
#[test]
fn a_mark_is_replaced_only_as_a_pair() {
    let lines = (1..2_000_u64).map(line).chain([
        "*.py".to_owned(),
        "see *.py and `x".to_owned(),
        "_a".to_owned(),
    ]);
    for line in lines {
        let shown = shown(&line, Draw::Full);
        for mark in ['`', '*', '_'] {
            let count = |text: &str| text.matches(mark).count();
            let gone = count(&line).saturating_sub(count(&shown));
            assert_eq!(gone % 2, 0, "{mark} in {line:?} shown {shown:?}");
        }
    }
}

/// Without attributes a line with no link is shown as it was written.
#[test]
fn without_attributes_no_mark_goes() {
    for seed in 1..2_000_u64 {
        let line = line(seed);
        assert_eq!(shown(&line, Draw::Marks), line);
    }
}

/// The marks the layout may replace, and what it draws for them.
const MARKS: &str = "`*_[]()>#|-:~+ \n\t│┆▎─┼";

/// Every other character of the text is in the rows, in order.
#[test]
fn nothing_but_a_mark_is_dropped() {
    let kept = |text: &str| -> String { text.chars().filter(|c| !MARKS.contains(*c)).collect() };
    for seed in 1..2_000_u64 {
        let text = text(seed, 60);
        for draw in [Draw::Full, Draw::Marks, Draw::Written] {
            // Wide enough that a table's cells are not parted over rows.
            let laid = rows(&text, Resume::default(), true, true, room(4_000, draw));
            let shown: Vec<&str> = laid.iter().map(|row| row.line.text.as_str()).collect();
            assert_eq!(kept(&shown.join("\n")), kept(&text), "{text:?}");
        }
    }
}

/// On a terminal without UTF-8 the layout adds nothing outside ASCII.
#[test]
fn the_layout_adds_only_ascii() {
    for seed in 1..400_u64 {
        let text: String = (text(seed, 60).chars()).filter(char::is_ascii).collect();
        for draw in [Draw::Full, Draw::Marks] {
            for row in rows(&text, Resume::default(), true, true, room(30, draw)) {
                let painted = glyph::plain_text(&row.line.text);
                assert!(painted.is_ascii(), "{painted:?} of {text:?}");
            }
        }
    }
}
