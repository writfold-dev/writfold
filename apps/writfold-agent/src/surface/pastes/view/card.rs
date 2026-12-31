//! Paste preview card rendered under the prompt when the cursor rests on a
//! folded paste (#1465).
use super::{SHORT_HEIGHT, clipped_content, has_at_name};
use crate::editor::Block;
use writfold_harness_view::cells::{Draw, Room, cells, fit_line};
use writfold_harness_view::inert;
use writfold_harness_view::line::{Join, Line, Tone};
use writfold_harness_view::paste_view;

fn short_card(block: Block, first: &str, size: &str, room: Room, ascii: bool) -> Line {
    let mut line = Line::parts(&[
        (Tone::Plain, "  "),
        (Tone::Strong, &format!("paste {}", block.number)),
        (Tone::Dim, &format!("  {size}  ")),
        (Tone::Faint, if ascii { "| " } else { "│ " }),
    ]);
    let prefix_w = cells(&line.text, room.measure);
    let inner = room.width.saturating_sub(prefix_w);
    for (tone, text) in clipped_content(first, inner, room, 0) {
        line.push(tone, &text);
    }
    fit_line(line.laid(0, Join::Added), room)
}

fn card_header(block: Block, slice: &str, size: &str, room: Room) -> Line {
    let (count, unit) = block.counted();
    let edited = if block.edited { " · edited" } else { "" };
    let mut header = Line::parts(&[
        (Tone::Plain, "  "),
        (Tone::Strong, &format!("paste {}", block.number)),
        (Tone::Dim, &format!("  {count} {unit} · {size}{edited}")),
    ]);
    let unseen = inert::counted(slice);
    if unseen.any() {
        let note = match (unseen.control, unseen.invisible) {
            (c, 0) => format!(" · ! {c} control"),
            (0, i) => format!(" · ! {i} invisible"),
            (c, i) => format!(" · ! {c} control, {i} invisible"),
        };
        header.push(Tone::Warn, &note);
    }
    fit_line(header.laid(0, Join::Added), room)
}

fn card_body_line(
    bar: &str,
    num_w: usize,
    idx: usize,
    text: &str,
    inner: usize,
    room: Room,
) -> Line {
    let mut line = Line::parts(&[
        (Tone::Faint, bar),
        (Tone::Dim, &format!("{:>num_w$}  ", idx.saturating_add(1))),
    ]);
    for (tone, part) in clipped_content(text, inner, room, 0) {
        line.push(tone, &part);
    }
    fit_line(line.laid(0, Join::Added), room)
}

/// Render the paste preview card under the prompt when the cursor is on a
/// folded paste (#1465).
pub(crate) fn card(block: Block, slice: &str, room: Room, height: usize) -> Vec<Line> {
    let ascii = room.draw == Draw::Written;
    let bar = if ascii { "  | " } else { "  │ " };
    let size = paste_view::size_label(slice.len());
    let raw_lines: Vec<&str> = slice
        .strip_suffix('\n')
        .unwrap_or(slice)
        .split('\n')
        .collect();
    if height < SHORT_HEIGHT {
        let first = raw_lines.first().copied().unwrap_or_default();
        return vec![short_card(block, first, &size, room, ascii)];
    }
    let mut out = vec![card_header(block, slice, &size, room)];
    let total = raw_lines.len().max(1);
    let num_w = total.to_string().len().max(3);
    let prefix_w = cells(bar, room.measure)
        .saturating_add(num_w)
        .saturating_add(2);
    let inner = room.width.saturating_sub(prefix_w);
    if raw_lines.len() <= 5 {
        for (i, text) in raw_lines.iter().enumerate() {
            out.push(card_body_line(bar, num_w, i, text, inner, room));
        }
    } else {
        for (i, text) in raw_lines.iter().enumerate().take(3) {
            out.push(card_body_line(bar, num_w, i, text, inner, room));
        }
        let more = raw_lines.len().saturating_sub(5);
        let ellipsis = if ascii { "~" } else { "…" };
        let gap = Line::parts(&[
            (Tone::Faint, bar),
            (
                Tone::Dim,
                &format!("{:>num_w$}  {more} more lines", ellipsis),
            ),
        ]);
        out.push(fit_line(gap.laid(0, Join::Added), room));
        let tail_start = raw_lines.len().saturating_sub(2);
        for (i, text) in raw_lines.iter().enumerate().skip(tail_start) {
            out.push(card_body_line(bar, num_w, i, text, inner, room));
        }
    }
    if has_at_name(slice) {
        let note = Line::new(
            Tone::Dim,
            "  An @name inside a paste is text: no file is read for it.",
        );
        out.push(fit_line(note.laid(0, Join::Added), room));
    }
    out
}
