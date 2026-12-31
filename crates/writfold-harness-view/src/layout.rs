//! Laying a block out into rows of a given width.
use crate::cells::{Look, Room, cells, rows};
use crate::{
    line::{Fill, Join, Line, Tone},
    paste_view::{self, PasteExpand},
    result,
    scene::{Block, BlockKind, RUNS_LONG},
    working::lasted,
};

pub(crate) mod fold;
pub mod places;
pub(crate) use head::head;

/// How many of a call's output rows are shown while it streams.
pub const OUTPUT_ROWS: usize = 4;

/// The gutters of a text block: its first row, then the rest.
pub const TEXT_GUTTERS: (&str, &str) = ("▸ ", "  ");

/// The width left for a text block's words once its gutter is drawn.
pub fn text_width(room: Room) -> usize {
    let gutter: usize = cells(TEXT_GUTTERS.0, room.measure);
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

fn call(block: &Block, room: Room, shown_rows: usize, trailer: bool, out: &mut Vec<Line>) {
    let glyph = if block.failed {
        Tone::Bad
    } else if block.open {
        Tone::Amber
    } else {
        Tone::Good
    };
    // A commit's few rows say what now exists: none is folded away (#853).
    let shown_rows = match block.head.starts_with("Commit(") {
        true => usize::MAX,
        false => shown_rows,
    };
    let form = form((shown_rows, trailer));
    let lead = if block.head.starts_with("Compose(") {
        let tone = if block.failed {
            Tone::Bad
        } else if block.open {
            Tone::Amber
        } else {
            Tone::Host
        };
        ("◆ ", tone)
    } else {
        ("● ", glyph)
    };
    fold::call_head(out, lead, &block.head, room, form);
    answer(block, room, out);
    let shown = last_lines(&block.body, shown_rows);
    let hidden = block.lines.saturating_sub(shown.len());
    if hidden > 0 {
        let note = format!("… {hidden} earlier lines");
        out.push(Line::parts(&[(Tone::Faint, "  │ "), (Tone::Dim, &note)]).laid(4, Join::Added));
    }
    let edit = block.head.starts_with("Edit(");
    let spawn = !block.open && !trailer && block.head.starts_with("Spawn(");
    let ran = block.ran.map(|(_, s)| s.saturating_mul(1_000));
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
        let (gutter, tone) = call_row_style(block.failed, row, at, hidden);
        rows(out, Look::new(gutter, "    ", Tone::Faint, tone), row, room);
    }
    // Slow and stuck look different when the time moves (#871).
    if block.open
        && let Some((_, ran_s)) = block.ran
        && ran_s >= RUNS_LONG
    {
        let time = format!("running \u{b7} {}", lasted(ran_s.saturating_mul(1_000)));
        let row = Line::parts(&[(Tone::Faint, "  ⎿ "), (Tone::Dim, &time)]).laid(4, Join::Added);
        out.push(crate::cells::fit_line(row, room));
    }
    result::closing(block, room, trailer, out);
}

fn call_row_style(failed: bool, row: &str, at: usize, hidden: usize) -> (&'static str, Tone) {
    if !failed {
        return ("  │ ", Tone::Dim);
    }
    if row.starts_with("next: ") {
        ("    ", Tone::Warn)
    } else if row.starts_with("\u{2717} ") {
        ("  ⎿ ", Tone::Bad)
    } else if at == 0 && hidden == 0 {
        ("  │ ", Tone::Bad)
    } else {
        ("  │ ", Tone::Dim)
    }
}

/// What the operator answered about this call.
fn answer(block: &Block, room: Room, out: &mut Vec<Line>) {
    if let Some(said) = &block.answer {
        rows(
            out,
            Look::new("  ⎿ ", "    ", Tone::Faint, Tone::Dim),
            said,
            room,
        );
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

/// How a call's head is drawn where `shown` rows of its output are.
fn form((shown_rows, trailer): (usize, bool)) -> fold::Form {
    match () {
        () if trailer => fold::Form::Whole,
        () if shown_rows == usize::MAX => fold::Form::Opened,
        () => fold::Form::Folded,
    }
}

/// Lay out `Session(start)` body rows: `last note` wraps at word boundaries and
/// caps at 3 rows in the transcript (`whole == false`), while the pager
/// (`whole == true`) shows the entire note (#984).
fn start_body(block: &Block, room: Room, whole: bool, out: &mut Vec<Line>) {
    const NOTE_MAX_ROWS: usize = 3;
    for row in block.body.lines() {
        if !whole && row.starts_with("last note") {
            let mut wrapped = Vec::new();
            rows(
                &mut wrapped,
                Look::new("  ⎿ ", "    ", Tone::Faint, Tone::Dim),
                row,
                room,
            );
            if wrapped.len() > NOTE_MAX_ROWS {
                let more = wrapped.len().saturating_sub(NOTE_MAX_ROWS);
                out.extend(wrapped.into_iter().take(NOTE_MAX_ROWS));
                let plural = if more == 1 { "row" } else { "rows" };
                let tail = format!("… {more} more {plural} · /kb to read it");
                rows(
                    out,
                    Look::new("    ", "    ", Tone::Faint, Tone::Dim),
                    &tail,
                    room,
                );
            } else {
                out.extend(wrapped);
            }
        } else {
            rows(
                out,
                Look::new("  ⎿ ", "    ", Tone::Faint, Tone::Dim),
                row,
                room,
            );
        }
    }
}

/// Lay one block out. The result depends only on the block and the room,
/// so it can be kept while the block's `rev` and the width hold.
pub fn lines(block: &Block, room: Room) -> Vec<Line> {
    laid(block, room, (OUTPUT_ROWS, false)).0
}

/// [`lines`] together with any prompt paste-word copy expansions (#1467).
pub fn lines_with_expands(block: &Block, room: Room) -> (Vec<Line>, Vec<PasteExpand>) {
    laid(block, room, (OUTPUT_ROWS, false))
}

/// Lay one block out with all of a call's output, for the pager: what the
/// live region folds is never lost, only shown here, and each receipt
/// line is followed by the trailer the model was given.
pub fn expanded(block: &Block, room: Room) -> Vec<Line> {
    laid(block, room, (usize::MAX, true)).0
}

/// [`expanded`] together with any prompt paste-word copy expansions (#1467).
pub fn expanded_with_expands(block: &Block, room: Room) -> (Vec<Line>, Vec<PasteExpand>) {
    laid(block, room, (usize::MAX, true))
}

/// All of a call's output and its receipt line, with no trailer: an
/// opened agent's transcript.
pub fn receipted(block: &Block, room: Room) -> Vec<Line> {
    laid(block, room, (usize::MAX, false)).0
}

/// [`receipted`] together with any prompt paste-word copy expansions (#1467).
pub fn receipted_with_expands(block: &Block, room: Room) -> (Vec<Line>, Vec<PasteExpand>) {
    laid(block, room, (usize::MAX, false))
}

/// `shown`: how many output rows of a call, and whether its trailer shows.
fn laid(block: &Block, room: Room, shown: (usize, bool)) -> (Vec<Line>, Vec<PasteExpand>) {
    let (shown_rows, trailer) = shown;
    let mut out = Vec::new();
    let mut expands = Vec::new();
    match block.kind {
        BlockKind::Prompt => {
            if let Some(paste) = &block.paste {
                let (rows, got) = paste_view::sent_prompt_rows(
                    &paste.raw,
                    &block.places,
                    &paste.blocks,
                    room,
                    trailer,
                );
                out.extend(rows);
                expands.extend(got);
            } else {
                let mut look = Look::new("❯ ", "  ", Tone::Dim, Tone::Strong);
                look.fill = Fill::Band;
                rows(&mut out, look, &block.head, room);
                places::tone_tokens(&mut out, &block.head, &block.places);
                places::tone(&mut out, &block.head, &block.named, Tone::Warn);
            }
        }
        BlockKind::Text => {
            let body = block.body.trim_end();
            let laid = crate::cache::text_rows(body, !block.open, room);
            out.extend((laid.iter().enumerate()).map(|(index, row)| text_line(index, &row.line)));
        }
        BlockKind::Call => call(block, room, shown_rows, trailer, &mut out),
        BlockKind::Host => {
            head(&mut out, ("◆ ", Tone::Host), &block.head, room);
            if block.head == "Session(start)" && !block.tail.is_empty() {
                start_body(block, room, trailer, &mut out);
            } else {
                // A report's or opening block is never folded away (#892, #984).
                let whole = block.head.starts_with("Writfold ")
                    || block.head.starts_with("Report(")
                    || block.head.starts_with("Attached(")
                    || block.head.contains("taken out")
                    || block.head.contains("withheld");
                let count = match whole || crate::scene::start::is_instructions(block) {
                    true => usize::MAX,
                    false => shown_rows,
                };
                for row in last_lines(&block.body, count) {
                    let row_tone = if row.contains("\u{2717} not attached:") {
                        Tone::Bad
                    } else {
                        crate::scene::opening_tone(&block.head, row)
                    };
                    rows(
                        &mut out,
                        Look::new("  ⎿ ", "    ", Tone::Faint, row_tone),
                        row,
                        room,
                    );
                }
            }
            crate::scene::start::closing(block, room, trailer, &mut out);
        }
        BlockKind::Refusal => {
            out.extend(crate::refusal::lines(block, room, form(shown)));
            answer(block, room, &mut out);
        }
        BlockKind::Notice => {
            rows(
                &mut out,
                Look::new("· ", "  ", Tone::Dim, Tone::Dim),
                &block.head,
                room,
            );
            if block.failed {
                crate::closing::stressed(&mut out, &block.head);
            }
        }
        BlockKind::Chosen => head::chosen(&mut out, &block.head, room),
        BlockKind::Report => crate::report::lines(&mut out, block, room),
    }
    (out, expands)
}

mod head;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_lines_are_read_from_the_end() {
        assert!(last_lines("", 4).is_empty());
        assert_eq!(last_lines("a\n", 4), ["a"]);
        assert_eq!(last_lines("a\nb\nc\n", 2), ["b", "c"]);
        assert_eq!(last_lines("a\n\nc\n", 4), ["a", "", "c"]);
    }
}
