//! Laying a block out into rows of a given width.
use crate::{
    line::{Fill, Join, Line, Tone},
    markdown::Draw,
    result,
    scene::{Block, BlockKind, RUNS_LONG},
    working::lasted,
};

pub mod places;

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

/// The gutters of a text block: its first row, then the rest.
pub const TEXT_GUTTERS: (&str, &str) = ("● ", "  ");

/// The width left for a text block's words once its gutter is drawn.
pub fn text_width(room: Room) -> usize {
    let gutter: usize = TEXT_GUTTERS.0.chars().map(room.measure).sum();
    room.width.saturating_sub(gutter)
}

/// One row of a text block, its gutter drawn.
pub fn text_line(index: usize, row: &Line) -> Line {
    let mut line = if index == 0 {
        Line::new(Tone::Accent, TEXT_GUTTERS.0)
    } else {
        Line::new(Tone::Plain, TEXT_GUTTERS.1)
    };
    line.chrome = line.text.len().saturating_add(row.chrome);
    line.joins = row.joins;
    for (tone, text) in row.runs() {
        line.push(tone, text);
    }
    line
}

/// The room a text block's rows have beside its gutter.
pub fn text_room(room: Room) -> Room {
    Room {
        width: text_width(room),
        ..room
    }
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

pub(crate) fn rows(out: &mut Vec<Line>, look: Look<'_>, text: &str, room: Room) {
    let inner = room
        .width
        .saturating_sub(look.first.chars().map(room.measure).sum());
    for (index, (joins, row)) in joined(text, inner, room.measure).into_iter().enumerate() {
        let (gutter, tone, chrome) = if index == 0 {
            (look.first, look.gutter, look.chrome)
        } else {
            (look.rest, Tone::Faint, look.rest.len())
        };
        let line = Line::parts(&[(tone, gutter), (look.tone, &row)]).filled(look.fill);
        out.push(line.laid(chrome, joins));
    }
}

/// A head row `● Tool(subject) rest`: the glyph in `glyph`, the tool's
/// name bold, its subject plain, anything after it dim. The subject ends at
/// the last `)` of the whole head, whichever row that stands on. A head that
/// is not of that shape, or whose name does not end on its first row, is
/// plain after its glyph.
pub(crate) fn head(out: &mut Vec<Line>, glyph: (&str, Tone), text: &str, room: Room) {
    let top = out.len();
    let look = Look::new(glyph.0, "  ", glyph.1, Tone::Plain);
    rows(out, look, text, room);
    let Some(open) = text.find('(').filter(|at| *at > 0) else {
        return;
    };
    let close =
        (text.rfind(')').filter(|at| *at > open)).map_or(text.len(), |at| at.saturating_add(1));
    // The rows again, as `rows` wrapped them, for where each one starts.
    let inner = (room.width).saturating_sub(glyph.0.chars().map(room.measure).sum());
    let wrapped = spans(text, inner, room.measure);
    if wrapped.first().is_none_or(|(_, row)| open >= row.len()) {
        return;
    }
    for (index, ((start, row), line)) in wrapped
        .into_iter()
        .zip(out.iter_mut().skip(top))
        .enumerate()
    {
        let (gutter, tone) = match index {
            0 => glyph,
            _ => ("  ", Tone::Faint),
        };
        let within = |at: usize| at.saturating_sub(start).min(row.len());
        let name = if index == 0 { within(open) } else { 0 };
        let (tool, rest) = row.split_at(name);
        let (subject, after) = rest.split_at(within(close).saturating_sub(name));
        *line = Line::parts(&[
            (tone, gutter),
            (Tone::Strong, tool),
            (Tone::Plain, subject),
            (Tone::Dim, after),
        ])
        .laid(line.chrome, line.joins);
    }
}

/// The width to lay out for and how to measure it.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub width: usize,
    pub measure: Measure,
    /// How the model's markdown is drawn.
    pub draw: Draw,
}

fn call(block: &Block, room: Room, shown_rows: usize, trailer: bool, out: &mut Vec<Line>) {
    let glyph = if block.failed {
        Tone::Bad
    } else if block.open {
        Tone::Amber
    } else {
        Tone::Good
    };
    head(out, ("● ", glyph), &block.head, room);
    let shown = last_lines(&block.body, shown_rows);
    let hidden = block.lines.saturating_sub(shown.len());
    if hidden > 0 {
        let note = format!("… {hidden} earlier lines");
        out.push(Line::parts(&[(Tone::Faint, "  ⎿ "), (Tone::Dim, &note)]));
    }
    let edit = block.head.starts_with("Edit(");
    let spawn = !block.open && !trailer && block.head.starts_with("Spawn(");
    let ran = block.since.map(|_| block.ran_s.saturating_mul(1_000));
    for (at, row) in shown.iter().enumerate() {
        let last = at.saturating_add(1) == shown.len();
        if let Some(cost) = (spawn && last).then(|| result::child(row, ran)).flatten() {
            let look = Look::new("  ⎿ ", "    ", Tone::Faint, Tone::Dim);
            rows(out, look, &cost, room);
            continue;
        }
        if edit && result::diff_rows(out, row, room).is_some() {
            continue;
        }
        // A failed call's first result row says why.
        let tone = if block.failed && at == 0 && hidden == 0 {
            Tone::Bad
        } else {
            Tone::Dim
        };
        rows(out, Look::new("  ⎿ ", "    ", Tone::Faint, tone), row, room);
    }
    // Slow and stuck look different when the time moves (#871).
    if block.open && block.ran_s >= RUNS_LONG {
        let time = format!(
            "running \u{b7} {}",
            lasted(block.ran_s.saturating_mul(1_000))
        );
        out.push(Line::parts(&[(Tone::Faint, "  ⎿ "), (Tone::Dim, &time)]));
    }
    result::closing(block, room, trailer, out);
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
    laid(block, room, (OUTPUT_ROWS, false))
}

/// Lay one block out with all of a call's output, for the pager: what the
/// live region folds is never lost, only shown here, and each receipt
/// line is followed by the trailer the model was given.
pub fn expanded(block: &Block, room: Room) -> Vec<Line> {
    laid(block, room, (usize::MAX, true))
}

/// All of a call's output and its receipt line, with no trailer: an
/// opened agent's transcript.
pub fn receipted(block: &Block, room: Room) -> Vec<Line> {
    laid(block, room, (usize::MAX, false))
}

/// `shown`: how many output rows of a call, and whether its trailer shows.
fn laid(block: &Block, room: Room, shown: (usize, bool)) -> Vec<Line> {
    let (shown_rows, trailer) = shown;
    let mut out = Vec::new();
    match block.kind {
        BlockKind::Prompt => {
            let mut look = Look::new("❯ ", "  ", Tone::Dim, Tone::Strong);
            look.fill = Fill::Band;
            rows(&mut out, look, &block.head, room);
            places::tone(&mut out, &block.head, &block.places);
        }
        BlockKind::Text => {
            let body = block.body.trim_end();
            let laid = crate::cache::text_rows(body, !block.open, room);
            out.extend((laid.iter().enumerate()).map(|(index, row)| text_line(index, &row.line)));
        }
        BlockKind::Call => call(block, room, shown_rows, trailer, &mut out),
        BlockKind::Host => {
            head(&mut out, ("◆ ", Tone::Host), &block.head, room);
            // A report's block is what left this machine, or why nothing
            // did: none of it is folded away (#892).
            let whole = block.head.starts_with("Report(");
            let count = match whole || crate::scene::start::is_instructions(block) {
                true => usize::MAX,
                false => shown_rows,
            };
            for row in last_lines(&block.body, count) {
                rows(
                    &mut out,
                    Look::new(
                        "  ⎿ ",
                        "    ",
                        Tone::Faint,
                        crate::scene::opening_tone(&block.head, row),
                    ),
                    row,
                    room,
                );
            }
            crate::scene::start::closing(block, room, trailer, &mut out);
        }
        BlockKind::Refusal => out.extend(crate::refusal::lines(block, room)),
        BlockKind::Notice => {
            rows(
                &mut out,
                Look::new("· ", "  ", Tone::Dim, Tone::Dim),
                &block.head,
                room,
            );
        }
        BlockKind::Report => crate::report::lines(&mut out, block, room),
    }
    out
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

    /// The tones of each row of a head, without its glyph.
    fn head_tones(text: &str, width: usize) -> Vec<Vec<(Tone, String)>> {
        let room = Room {
            width,
            measure: one,
            draw: Draw::Full,
        };
        let mut out = Vec::new();
        head(&mut out, ("● ", Tone::Bad), text, room);
        (out.iter())
            .map(|line| {
                (line.runs().skip(1))
                    .map(|(tone, text)| (tone, text.to_owned()))
                    .collect()
            })
            .collect()
    }

    fn dim(rows: &[Vec<(Tone, String)>]) -> Vec<(usize, &str)> {
        (rows.iter().enumerate())
            .flat_map(|(at, row)| row.iter().map(move |run| (at, run)))
            .filter(|(_, (tone, _))| *tone == Tone::Dim)
            .map(|(at, (_, text))| (at, text.as_str()))
            .collect()
    }

    /// A `)` in the first row of a wrapped subject does not end it (#1308).
    #[test]
    fn a_wrapped_subject_is_plain_on_every_row() {
        let text = "Run(test \"$(git branch --show-current)\" = topic && git merge --ff-only \
                    origin/main && make check)";
        let rows = head_tones(text, 60);
        assert!(rows.len() > 1);
        assert_eq!(dim(&rows), []);
        assert!(rows.iter().all(|row| {
            row.iter()
                .all(|(tone, _)| matches!(tone, Tone::Plain | Tone::Strong))
        }));
    }

    #[test]
    fn what_follows_a_wrapped_subject_is_dim_on_its_row() {
        let rows = head_tones("Mail(a → b) · delivered with this request", 20);
        assert!(rows.len() > 1);
        let said: Vec<(usize, &str)> = dim(&rows);
        assert_eq!(said.first(), Some(&(0, " ·")));
        assert!(said.iter().any(|(at, _)| *at > 0), "{said:?}");
        // The subject's own row holds nothing dim before the `)`.
        assert_eq!(rows[0][1], (Tone::Plain, "(a → b)".to_owned()));
    }

    #[test]
    fn a_word_that_fits_is_not_cut() {
        assert_eq!(wrap("one two three", 7, one), ["one two", "three"]);
        assert_eq!(wrap("", 7, one), [""]);
    }
}
