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
    let full: usize = text.chars().map(room.measure).sum();
    if full <= room.width {
        return text.to_owned();
    }
    // The mark takes what the measure says; no room for a wide one, nothing.
    let mark = (room.measure)('…');
    if mark > room.width {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0_usize;
    for letter in text.chars() {
        let wide = (room.measure)(letter);
        if used.saturating_add(wide).saturating_add(mark) > room.width {
            break;
        }
        out.push(letter);
        used = used.saturating_add(wide);
    }
    out.push('…');
    out
}

/// `line` cut to `room.width` cells, with `…` where it was cut; its
/// tones and fill are kept up to the cut.
pub fn fit_line(mut line: Line, room: Room) -> Line {
    let full: usize = line.text.chars().map(room.measure).sum();
    if full <= room.width {
        return line;
    }
    let mark = (room.measure)('…');
    let mut used = 0_usize;
    let mut cut = 0_usize;
    for (at, letter) in line.text.char_indices() {
        let wide = (room.measure)(letter);
        if used.saturating_add(wide).saturating_add(mark) > room.width {
            break;
        }
        used = used.saturating_add(wide);
        cut = at.saturating_add(letter.len_utf8());
    }
    line.truncate(cut);
    if mark <= room.width {
        line.push(Tone::Faint, "…");
    }
    line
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
}
