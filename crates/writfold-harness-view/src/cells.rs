//! What every screen is laid out with: the width of a text in cells, the
//! cut, the wrap and the pad. It names nothing above [`crate::line`].
pub mod check;
use crate::line::{Fill, Join, Line, Tone};
pub use check::{Declared, Finding, Table, assert_frame, check, uncovered};

/// The display width of one character, supplied by the edge (the terminal
/// decides it, not this crate).
pub type Measure = fn(char) -> usize;

/// How much of markdown the terminal can show.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Draw {
    Full,
    /// No attributes (`NO_COLOR`, a dumb terminal): the marks that a
    /// tone would replace stay.
    Marks,
    /// The text as it was written.
    Written,
}

/// The width to lay out for and how to measure it.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub width: usize,
    pub measure: Measure,
    /// How the model's markdown is drawn.
    pub draw: Draw,
}

/// The cells `text` takes.
pub fn cells(text: &str, measure: Measure) -> usize {
    text.chars().map(measure).sum()
}

/// `text` and blanks up to `width` cells; `text` alone when it is as wide.
pub fn pad(text: &str, width: usize, measure: Measure) -> String {
    let blanks = width.saturating_sub(cells(text, measure));
    format!("{text}{}", " ".repeat(blanks))
}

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
        // A row is begun once a word is on it, an empty one too: the spaces
        // a row starts with are its indent.
        let mut begun = false;
        for word in paragraph.split(' ') {
            let needs: usize = word.chars().map(measure).sum();
            let gap = usize::from(begun);
            begun = true;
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

/// [`wrap`], with what stood in `text` between each row and the one above.
pub fn joined(text: &str, width: usize, measure: Measure) -> Vec<(Join, String)> {
    let mut end = None;
    (spans(text, width, measure).into_iter())
        .map(|(start, row)| {
            let joins = match end {
                None => Join::Break,
                Some(end) => between(text, end, start),
            };
            end = Some(start.saturating_add(row.len()));
            (joins, row)
        })
        .collect()
}

/// What stands in `text` from the end of a row to the start of the next.
pub(crate) fn between(text: &str, end: usize, start: usize) -> Join {
    match text.get(end..start) {
        Some(gap) if gap.contains('\n') => Join::Break,
        Some("") => Join::Cut,
        _ => Join::Space,
    }
}

/// `text` cut to `room.width` cells, with `…` where it was cut: for rows
/// that must stay one row (status, footer).
pub fn fit(text: &str, room: Room) -> String {
    if cells(text, room.measure) <= room.width {
        return text.to_owned();
    }
    let mark = (room.measure)('…');
    let kept = keep_chars(
        text,
        room.measure,
        room.width,
        mark,
        writfold_cells::cut::End::Back,
    );
    let mut out: String = text.chars().take(kept.count).collect();
    if kept.marked {
        out.push('…');
    }
    out
}

/// `line` cut to `room.width` cells, with `…` where it was cut; its
/// tones and fill are kept up to the cut.
pub fn fit_line(mut line: Line, room: Room) -> Line {
    if cells(&line.text, room.measure) <= room.width {
        return line;
    }
    let mark = (room.measure)('…');
    let kept = keep_chars(
        &line.text,
        room.measure,
        room.width,
        mark,
        writfold_cells::cut::End::Back,
    );
    let cut = line
        .text
        .char_indices()
        .nth(kept.count)
        .map_or(line.text.len(), |(at, _)| at);
    line.truncate(cut);
    if kept.marked {
        line.push(Tone::Faint, "…");
    }
    line
}

/// Call [`writfold_cells::cut::keep`] on the character widths of `text`,
/// using a stack buffer for short lines to avoid per-row heap allocation.
fn keep_chars(
    text: &str,
    measure: Measure,
    width: usize,
    mark: usize,
    end: writfold_cells::cut::End,
) -> writfold_cells::cut::Kept {
    let mut stack = [0_usize; 128];
    let mut len = 0_usize;
    for ch in text.chars() {
        let Some(slot) = stack.get_mut(len) else {
            let widths: Vec<usize> = text.chars().map(measure).collect();
            return writfold_cells::cut::keep(&widths, width, mark, end);
        };
        *slot = measure(ch);
        len = len.saturating_add(1);
    }
    writfold_cells::cut::keep(stack.get(..len).unwrap_or(&[]), width, mark, end)
}

/// One text slot placed on a row by [`draw_row`].
pub struct Slot<'a> {
    pub part: writfold_cells::row::Part,
    pub runs: &'a [(Tone, &'a str)],
    pub cut: writfold_cells::cut::End,
}

/// Place `slots` in `room.width` with [`writfold_cells::row::place`] and draw
/// each kept slot at its decided start, cut to its decided width by
/// [`writfold_cells::cut::keep`].
pub fn draw_row(slots: &[Slot<'_>], room: Room) -> Line {
    let parts: Vec<writfold_cells::row::Part> = slots.iter().map(|s| s.part).collect();
    let spans = writfold_cells::row::place(room.width, &parts);
    let mark = (room.measure)('…');
    let mut out = Line::new(Tone::Plain, String::new());
    let mut used = 0_usize;
    for (slot, span) in slots.iter().zip(spans) {
        let Some(span) = span else {
            continue;
        };
        let blanks = span.start.saturating_sub(used);
        if blanks > 0 {
            out.push(Tone::Plain, &" ".repeat(blanks));
            used = used.saturating_add(blanks);
        }
        let mut piece = Line::parts(slot.runs);
        let widths: Vec<usize> = piece.text.chars().map(room.measure).collect();
        let kept = writfold_cells::cut::keep(&widths, span.width, mark, slot.cut);
        if kept.marked || kept.count < widths.len() {
            match slot.cut {
                writfold_cells::cut::End::Back => {
                    let cut = piece
                        .text
                        .char_indices()
                        .nth(kept.count)
                        .map_or(piece.text.len(), |(at, _)| at);
                    piece.truncate(cut);
                    if kept.marked {
                        piece.push(Tone::Faint, "…");
                    }
                }
                writfold_cells::cut::End::Front => {
                    let drop = widths.len().saturating_sub(kept.count);
                    let tail: String = piece.text.chars().skip(drop).collect();
                    let tone = slot.runs.first().map_or(Tone::Plain, |(t, _)| *t);
                    piece = Line::new(Tone::Plain, String::new());
                    if kept.marked {
                        piece.push(Tone::Faint, "…");
                    }
                    piece.push(tone, &tail);
                }
            }
        }
        for (tone, text) in piece.runs() {
            out.push(tone, text);
            used = used.saturating_add(cells(text, room.measure));
        }
    }
    out
}

/// How a block's rows are drawn: the first row's gutter and its tone,
/// the later rows' gutter, the text's tone and the rows' background.
#[derive(Clone, Copy)]
pub(crate) struct Look<'a> {
    pub(crate) first: &'a str,
    pub(crate) rest: &'a str,
    pub(crate) gutter: Tone,
    pub(crate) tone: Tone,
    pub(crate) fill: Fill,
    /// The bytes of `first` that are the layout's and not words.
    pub(crate) chrome: usize,
}

impl<'a> Look<'a> {
    pub(crate) fn new(first: &'a str, rest: &'a str, gutter: Tone, tone: Tone) -> Self {
        Look {
            first,
            rest,
            gutter,
            tone,
            fill: Fill::None,
            chrome: first.len(),
        }
    }
}

/// `text` wrapped under a gutter, a row of `out` each.
pub(crate) fn rows(out: &mut Vec<Line>, look: Look<'_>, text: &str, room: Room) {
    let gutter_w = cells(look.first, room.measure).max(cells(look.rest, room.measure));
    let inner = room.width.saturating_sub(gutter_w);
    for (index, (joins, row)) in joined(text, inner, room.measure).into_iter().enumerate() {
        let (gutter, tone, chrome) = if index == 0 {
            (look.first, look.gutter, look.chrome)
        } else {
            (look.rest, Tone::Faint, look.rest.len())
        };
        let line = Line::parts(&[(tone, gutter), (look.tone, &row)]).filled(look.fill);
        out.push(fit_line(line.laid(chrome, joins), room));
    }
}

#[cfg(any(test, kani))]
mod bounded;
#[cfg(test)]
mod tests {
    use super::*;

    fn one(_: char) -> usize {
        1
    }

    fn wide(letter: char) -> usize {
        if letter == '界' { 2 } else { 1 }
    }

    /// The spaces a row starts with are its indent, and stay (code, diffs).
    #[test]
    fn a_rows_indent_is_kept() {
        assert_eq!(wrap("    let x;\n  y", 20, one), ["    let x;", "  y"]);
        assert_eq!(wrap("44 -     total", 20, one), ["44 -     total"]);
        assert_eq!(wrap("", 20, one), [""]);
    }

    #[test]
    fn rows_never_exceed_the_width_and_lose_no_letter() {
        let text = "alpha beta  gamma\nsupercalifragilistic 界界界 z";
        for width in 1..24 {
            let rows = wrap(text, width, wide);
            for row in &rows {
                let used = cells(row, wide);
                assert!(used <= width.max(2), "{row:?} at {width}");
            }
            let kept: String = rows.concat().split(' ').collect();
            let wanted: String = text.replace(['\n', ' '], "");
            assert_eq!(kept, wanted, "width {width}");
        }
    }

    #[test]
    fn a_word_that_fits_is_not_cut() {
        assert_eq!(wrap("one two three", 7, one), ["one two", "three"]);
        assert_eq!(wrap("", 7, one), [""]);
    }

    /// `draw_row` places every kept slot at the exact start decided by
    /// `writfold_cells::row::place` and never exceeds the decided width.
    #[test]
    fn draw_row_matches_kernel_spans() {
        use writfold_cells::{
            cut::End,
            row::{Kind, Part, place},
        };
        let fixed = |w, gap, rank, stays| Part {
            want: w,
            reserve: w,
            least: w,
            gap,
            kind: Kind::Fixed,
            rank,
            stays,
        };
        let yields = |w, least, gap, rank| Part {
            want: w,
            reserve: w,
            least,
            gap,
            kind: Kind::Yields,
            rank,
            stays: true,
        };
        let texts = ["esc back", "branch-name-long", "clean", "ahead 2"];
        let parts = [
            fixed(cells(texts[0], wide), 0, 3, true),
            yields(cells(texts[1], wide), 3, 2, 1),
            fixed(cells(texts[2], wide), 2, 2, true),
            fixed(cells(texts[3], wide), 2, 0, false),
        ];
        let slots = [
            Slot {
                part: parts[0],
                runs: &[(Tone::Plain, texts[0])],
                cut: End::Back,
            },
            Slot {
                part: parts[1],
                runs: &[(Tone::Plain, texts[1])],
                cut: End::Back,
            },
            Slot {
                part: parts[2],
                runs: &[(Tone::Dim, texts[2])],
                cut: End::Back,
            },
            Slot {
                part: parts[3],
                runs: &[(Tone::Dim, texts[3])],
                cut: End::Front,
            },
        ];
        for width in 0..=50 {
            let room = Room {
                width,
                measure: wide,
                draw: Draw::Full,
            };
            let line = draw_row(&slots, room);
            let spans = place(width, &parts);
            let used = cells(&line.text, wide);
            let expected_end = spans
                .iter()
                .flatten()
                .map(|s| s.start.saturating_add(s.width))
                .max()
                .unwrap_or(0);
            assert!(
                used <= width,
                "width {width}: {used} > {width} ({:?})",
                line.text
            );
            assert!(
                used <= expected_end,
                "width {width}: {used} > {expected_end}"
            );
        }
    }
}
