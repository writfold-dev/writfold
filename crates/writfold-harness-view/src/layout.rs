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
    spans(text, width, measure)
        .into_iter()
        .map(|(_, row)| row)
        .collect()
}

/// [`wrap`], with the byte offset in `text` where each row starts.
///
/// Wrapping is greedy, so a row start is a fresh state: wrapping the text
/// from any row's start gives the same rows from there on. A stream that
/// only appends can therefore keep every row before the one its last word
/// starts on (see [`crate::cache`]).
pub fn spans(text: &str, width: usize, measure: Measure) -> Vec<(usize, String)> {
    let width = width.max(1);
    let mut rows = Vec::new();
    let mut base = 0_usize;
    for paragraph in text.split('\n') {
        let mut row = String::new();
        let mut start = base;
        let mut used = 0_usize;
        let mut at = base;
        for word in paragraph.split(' ') {
            let needs: usize = word.chars().map(measure).sum();
            let gap = usize::from(!row.is_empty());
            if used.saturating_add(gap).saturating_add(needs) <= width {
                if gap == 1 {
                    row.push(' ');
                } else {
                    start = at;
                }
                row.push_str(word);
                used = used.saturating_add(gap).saturating_add(needs);
            } else {
                if !row.is_empty() {
                    rows.push((start, std::mem::take(&mut row)));
                }
                used = 0;
                start = at;
                let mut pos = at;
                for letter in word.chars() {
                    let wide = measure(letter);
                    if used.saturating_add(wide) > width && !row.is_empty() {
                        rows.push((start, std::mem::take(&mut row)));
                        used = 0;
                        start = pos;
                    }
                    row.push(letter);
                    used = used.saturating_add(wide);
                    pos = pos.saturating_add(letter.len_utf8());
                }
            }
            at = at.saturating_add(word.len()).saturating_add(1);
        }
        rows.push((start, row));
        base = base.saturating_add(paragraph.len()).saturating_add(1);
    }
    rows
}

/// `text` cut to `room.width` cells, with `…` where it was cut: for rows
/// that must stay one row (status, footer).
pub fn fit(text: &str, room: Room) -> String {
    let full: usize = text.chars().map(room.measure).sum();
    if full <= room.width {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut used = 0_usize;
    for letter in text.chars() {
        let wide = (room.measure)(letter);
        if used.saturating_add(wide).saturating_add(1) > room.width {
            break;
        }
        out.push(letter);
        used = used.saturating_add(wide);
    }
    out.push('…');
    out
}

/// The gutters of a text block: its first row, then the rest.
pub const TEXT_GUTTERS: (&str, &str) = ("● ", "  ");

/// The width left for a text block's words once its gutter is drawn.
pub fn text_width(room: Room) -> usize {
    let gutter: usize = TEXT_GUTTERS.0.chars().map(room.measure).sum();
    room.width.saturating_sub(gutter)
}

/// One row of a text block, its gutter drawn.
pub fn text_line(index: usize, row: &str) -> Line {
    let gutter = if index == 0 {
        TEXT_GUTTERS.0
    } else {
        TEXT_GUTTERS.1
    };
    Line::new(Tone::Plain, format!("{gutter}{row}"))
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

fn call(block: &Block, room: Room, shown_rows: usize, out: &mut Vec<Line>) {
    let tone = if block.failed {
        Tone::Bad
    } else {
        Tone::Accent
    };
    rows(out, tone, "● ", "  ", &block.head, room);
    let shown = last_lines(&block.body, shown_rows);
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
    laid(block, room, OUTPUT_ROWS)
}

/// Lay one block out with all of a call's output, for the pager: what the
/// live region folds is never lost, only shown here.
pub fn expanded(block: &Block, room: Room) -> Vec<Line> {
    laid(block, room, usize::MAX)
}

fn laid(block: &Block, room: Room, shown_rows: usize) -> Vec<Line> {
    let mut out = Vec::new();
    match block.kind {
        BlockKind::Prompt => rows(&mut out, Tone::Accent, "❯ ", "  ", &block.head, room),
        BlockKind::Text => {
            let body = block.body.trim_end();
            let laid = wrap(body, text_width(room), room.measure);
            out.extend((laid.iter().enumerate()).map(|(index, row)| text_line(index, row)));
        }
        BlockKind::Call => call(block, room, shown_rows, &mut out),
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
