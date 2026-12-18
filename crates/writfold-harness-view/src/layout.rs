//! Laying a block out into rows of a given width.
use crate::{
    line::{Line, Tone},
    scene::{Block, BlockKind},
};

/// The display width of one character, supplied by the edge (the terminal
/// decides it, not this crate).
pub type Measure = fn(char) -> usize;

/// How many of a call's output rows are shown while it streams.
pub const OUTPUT_ROWS: usize = 4;

/// Break text into rows no wider than `width`. Words stay whole when they
/// fit on a row; a longer word is cut. A line break in the text is kept.
pub fn wrap(text: &str, width: usize, measure: Measure) -> Vec<String> {
    let width = width.max(1);
    let mut rows = Vec::new();
    for paragraph in text.split('\n') {
        let mut row = String::new();
        let mut used = 0_usize;
        for word in paragraph.split(' ') {
            let needs: usize = word.chars().map(measure).sum();
            let gap = usize::from(!row.is_empty());
            if used.saturating_add(gap).saturating_add(needs) <= width {
                if gap == 1 {
                    row.push(' ');
                }
                row.push_str(word);
                used = used.saturating_add(gap).saturating_add(needs);
                continue;
            }
            if !row.is_empty() {
                rows.push(std::mem::take(&mut row));
            }
            used = 0;
            for letter in word.chars() {
                let wide = measure(letter);
                if used.saturating_add(wide) > width && !row.is_empty() {
                    rows.push(std::mem::take(&mut row));
                    used = 0;
                }
                row.push(letter);
                used = used.saturating_add(wide);
            }
        }
        rows.push(row);
    }
    rows
}

fn rows(out: &mut Vec<Line>, tone: Tone, first: &str, rest: &str, text: &str, room: Room) {
    let inner = room
        .width
        .saturating_sub(first.chars().map(room.measure).sum());
    for (index, row) in wrap(text, inner, room.measure).into_iter().enumerate() {
        let gutter = if index == 0 { first } else { rest };
        out.push(Line::new(tone, format!("{gutter}{row}")));
    }
}

/// The width to lay out for and how to measure it.
#[derive(Clone, Copy)]
pub struct Room {
    pub width: usize,
    pub measure: Measure,
}

fn call(block: &Block, room: Room, out: &mut Vec<Line>) {
    let tone = if block.failed {
        Tone::Bad
    } else {
        Tone::Accent
    };
    rows(out, tone, "● ", "  ", &block.head, room);
    let shown = last_lines(&block.body, OUTPUT_ROWS);
    let hidden = block.lines.saturating_sub(shown.len());
    if hidden > 0 {
        out.push(Line::new(
            Tone::Dim,
            format!("  ⎿ … {hidden} earlier lines"),
        ));
    }
    for row in &shown {
        rows(out, Tone::Dim, "  ⎿ ", "    ", row, room);
    }
    if !block.tail.is_empty() {
        let tone = if block.failed { Tone::Bad } else { Tone::Good };
        rows(out, tone, "  ⎿ ", "    ", &block.tail, room);
    }
}

/// The last `count` lines of a call's output, oldest first, found from
/// the end: the cost is the rows shown, not the output's length.
fn last_lines(body: &str, count: usize) -> Vec<&str> {
    let body = body.strip_suffix('\n').unwrap_or(body);
    if body.is_empty() {
        return Vec::new();
    }
    let mut shown: Vec<&str> = body.rsplit('\n').take(count).collect();
    shown.reverse();
    shown
}

/// Lay one block out. The result depends only on the block and the room,
/// so it can be kept while the block's `rev` and the width hold.
pub fn lines(block: &Block, room: Room) -> Vec<Line> {
    let mut out = Vec::new();
    match block.kind {
        BlockKind::Prompt => rows(&mut out, Tone::Accent, "❯ ", "  ", &block.head, room),
        BlockKind::Text => rows(
            &mut out,
            Tone::Plain,
            "● ",
            "  ",
            block.body.trim_end(),
            room,
        ),
        BlockKind::Call => call(block, room, &mut out),
        BlockKind::Refusal => {
            rows(&mut out, Tone::Bad, "✗ ", "  ", &block.head, room);
            if !block.tail.is_empty() {
                rows(&mut out, Tone::Warn, "  ", "  ", &block.tail, room);
            }
        }
        BlockKind::Notice => rows(&mut out, Tone::Dim, "· ", "  ", &block.head, room),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(_: char) -> usize {
        1
    }

    fn wide(letter: char) -> usize {
        if letter == '界' { 2 } else { 1 }
    }

    #[test]
    fn rows_never_exceed_the_width_and_lose_no_letter() {
        let text = "alpha beta  gamma\nsupercalifragilistic 界界界 z";
        for width in 1..24 {
            let rows = wrap(text, width, wide);
            for row in &rows {
                let used: usize = row.chars().map(wide).sum();
                assert!(used <= width.max(2), "{row:?} at {width}");
            }
            let kept: String = rows.concat().split(' ').collect();
            let wanted: String = text.replace(['\n', ' '], "");
            assert_eq!(kept, wanted, "width {width}");
        }
    }

    #[test]
    fn the_last_lines_are_read_from_the_end() {
        assert!(last_lines("", 4).is_empty());
        assert_eq!(last_lines("a\n", 4), ["a"]);
        assert_eq!(last_lines("a\nb\nc\n", 2), ["b", "c"]);
        assert_eq!(last_lines("a\n\nc\n", 4), ["a", "", "c"]);
    }

    #[test]
    fn a_word_that_fits_is_not_cut() {
        assert_eq!(wrap("one two three", 7, one), ["one two", "three"]);
        assert_eq!(wrap("", 7, one), [""]);
    }
}
