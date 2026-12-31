//! Box layout for [`super::State`], reusing `decide`'s escaping, wrapping, and
//! filled-tab conventions without duplicating cell math.
use super::{Does, MAX_DOES_PER_ROW, MIN_DOES_ROWS, Row, State};
use crate::cells::{Measure, Room, cells, fit_line};
use crate::decide::{command_rows, escape};
use crate::line::{Fill, Line, Tone};

const GUTTER: &str = "│  ";

pub(super) fn paint(state: &State, room: Room) -> Vec<Line> {
    let mut out = Vec::new();
    out.push(fit_line(header(state, room), room));
    out.push(fit_line(Line::new(Tone::Faint, "│"), room));
    push_wrapped(&mut out, &state.spec().lead, Tone::Strong, room);
    if let Some(note) = &state.spec().note
        && !note.is_empty()
    {
        push_wrapped(&mut out, note, Tone::Dim, room);
    }
    out.push(fit_line(Line::new(Tone::Faint, "│"), room));
    push_rows(&mut out, state, room);
    out.push(fit_line(Line::new(Tone::Faint, "│"), room));
    push_does(&mut out, state, room);
    out.push(fit_line(Line::new(Tone::Faint, "│"), room));
    out.push(fit_line(footer(state, room), room));
    out
}

fn header(state: &State, room: Room) -> Line {
    let mut line = Line::new(Tone::Faint, "┌─ ");
    let title = escape(&state.spec().title);
    let chip = if state.bare {
        format!("[ ? {title} ]")
    } else {
        format!("  ? {title}  ")
    };
    line.push(Tone::TabOpen, &chip);
    let count = match state.ticked_count() {
        0 => "nothing ticked".to_owned(),
        n => format!("{n} ticked"),
    };
    let used = cells(&line.text, room.measure).saturating_add(cells(&count, room.measure));
    if let Some(space) = room.width.checked_sub(used).filter(|&s| s >= 2) {
        line.push(Tone::Plain, &" ".repeat(space));
        line.push(Tone::Dim, &count);
    }
    line
}

fn push_wrapped(out: &mut Vec<Line>, text: &str, tone: Tone, room: Room) {
    let gutter_w = cells(GUTTER, room.measure);
    let width = room.width.saturating_sub(gutter_w).max(1);
    for chunk in wrap_words(text, width, room.measure) {
        let mut line = Line::new(Tone::Faint, GUTTER);
        line.push(tone, &chunk);
        out.push(fit_line(line, room));
    }
}

fn push_rows(out: &mut Vec<Line>, state: &State, room: Room) {
    let rows = &state.spec().rows;
    let num_w = rows.len().max(1).to_string().len();
    let max_label = rows
        .iter()
        .map(|r| cells(&escape(&r.label), room.measure))
        .max()
        .unwrap_or(0);
    let gutter_w = cells(GUTTER, room.measure);
    let prefix_after_gutter = 2_usize
        .saturating_add(num_w)
        .saturating_add(2)
        .saturating_add(4);
    let prefix_w = gutter_w.saturating_add(prefix_after_gutter);
    let label_col = max_label.saturating_add(2);
    let wide = room.width > 60
        && room
            .width
            .saturating_sub(prefix_w.saturating_add(label_col))
            >= 20;
    for (idx, row) in rows.iter().enumerate() {
        let focused = idx == state.focused();
        let ticked = state.is_ticked(idx);
        let ctx = RowLayout {
            num_w,
            prefix_after_gutter,
            prefix_w,
            label_col,
            wide,
        };
        push_one_row(out, row, idx, (focused, ticked), ctx, room);
    }
}

#[derive(Clone, Copy)]
struct RowLayout {
    num_w: usize,
    prefix_after_gutter: usize,
    prefix_w: usize,
    label_col: usize,
    wide: bool,
}

fn push_one_row(
    out: &mut Vec<Line>,
    row: &Row,
    idx: usize,
    (focused, ticked): (bool, bool),
    ctx: RowLayout,
    room: Room,
) {
    let mut head = Line::new(Tone::Faint, GUTTER);
    head.push(Tone::Accent, if focused { "▸ " } else { "  " });
    head.push(
        Tone::Dim,
        &format!("{:>width$}  ", idx.saturating_add(1), width = ctx.num_w),
    );
    head.push(
        if ticked { Tone::Accent } else { Tone::Dim },
        if ticked { "[x]" } else { "[ ]" },
    );
    head.push(Tone::Plain, " ");
    let label = escape(&row.label);
    head.push(Tone::Strong, &label);
    let says_tone = if focused { Tone::Plain } else { Tone::Dim };
    if ctx.wide {
        let pad = ctx.label_col.saturating_sub(cells(&label, room.measure));
        head.push(Tone::Plain, &" ".repeat(pad));
        let says_w = room
            .width
            .saturating_sub(ctx.prefix_w.saturating_add(ctx.label_col))
            .max(1);
        let mut parts = wrap_words(&row.says, says_w, room.measure).into_iter();
        if let Some(first) = parts.next() {
            head.push(says_tone, &first);
        }
        if focused {
            head = head.filled(Fill::Focus);
        }
        out.push(fit_line(head, room));
        let indent = " ".repeat(ctx.prefix_after_gutter.saturating_add(ctx.label_col));
        for rest in parts {
            let mut cont = Line::new(Tone::Faint, GUTTER);
            cont.push(Tone::Plain, &indent);
            cont.push(says_tone, &rest);
            out.push(fit_line(cont, room));
        }
    } else {
        if focused {
            head = head.filled(Fill::Focus);
        }
        out.push(fit_line(head, room));
        let says_w = room.width.saturating_sub(ctx.prefix_w).max(1);
        let indent = " ".repeat(ctx.prefix_after_gutter);
        for part in wrap_words(&row.says, says_w, room.measure) {
            let mut cont = Line::new(Tone::Faint, GUTTER);
            cont.push(Tone::Plain, &indent);
            cont.push(says_tone, &part);
            out.push(fit_line(cont, room));
        }
    }
}

fn push_does(out: &mut Vec<Line>, state: &State, room: Room) {
    let label_w = does_label_width(state, room);
    let fixed_height = state
        .spec()
        .rows
        .iter()
        .map(|row| render_does(&row.does, label_w, room).len())
        .max()
        .unwrap_or(0)
        .max(MIN_DOES_ROWS);
    let rendered = state
        .spec()
        .rows
        .get(state.focused())
        .map(|row| render_does(&row.does, label_w, room))
        .unwrap_or_default();
    let shown = rendered.len();
    for line in rendered {
        out.push(fit_line(line, room));
    }
    for _ in shown..fixed_height {
        out.push(fit_line(Line::new(Tone::Faint, "│"), room));
    }
}

fn does_label_width(state: &State, room: Room) -> usize {
    let gutter_w = cells(GUTTER, room.measure);
    let max_lbl = state
        .spec()
        .rows
        .iter()
        .flat_map(|row| row.does.iter().take(MAX_DOES_PER_ROW))
        .map(|d| cells(&escape(&d.label), room.measure))
        .max()
        .unwrap_or(0);
    let want = max_lbl.max(6).saturating_add(2);
    let cap = room
        .width
        .saturating_sub(gutter_w.saturating_add(12))
        .max(4);
    want.min(cap)
}

fn render_does(does: &[Does], label_w: usize, room: Room) -> Vec<Line> {
    let gutter_w = cells(GUTTER, room.measure);
    let text_w = room
        .width
        .saturating_sub(gutter_w.saturating_add(label_w))
        .max(1);
    let mut out = Vec::new();
    let mut prev: Option<&str> = None;
    for item in does.iter().take(MAX_DOES_PER_ROW) {
        let same = prev == Some(item.label.as_str());
        prev = Some(item.label.as_str());
        let label = if same {
            String::new()
        } else {
            escape(&item.label)
        };
        if let Some(cmd) = item.text.strip_prefix("$ ") {
            push_does_command(&mut out, &label, cmd, label_w, text_w, room);
        } else {
            push_does_prose(&mut out, &label, &item.text, label_w, text_w, room);
        }
    }
    out
}

fn push_does_command(
    out: &mut Vec<Line>,
    label: &str,
    cmd: &str,
    label_w: usize,
    text_w: usize,
    room: Room,
) {
    let cmd_w = text_w.saturating_sub(2).max(1);
    let pad_lbl = " ".repeat(label_w.saturating_sub(cells(label, room.measure)));
    let blank_lbl = " ".repeat(label_w);
    let lines = wrap_words(cmd, cmd_w, room.measure);
    for (idx, chunk) in lines.into_iter().enumerate() {
        let mut line = Line::new(Tone::Faint, GUTTER);
        if idx == 0 {
            line.push(Tone::Dim, label);
            line.push(Tone::Dim, &pad_lbl);
            line.push(Tone::Dim, "$ ");
        } else {
            line.push(Tone::Dim, &blank_lbl);
            line.push(Tone::Faint, "┆ ");
        }
        line.push(Tone::Strong, &chunk);
        out.push(line);
    }
}

fn push_does_prose(
    out: &mut Vec<Line>,
    label: &str,
    text: &str,
    label_w: usize,
    text_w: usize,
    room: Room,
) {
    let pad_lbl = " ".repeat(label_w.saturating_sub(cells(label, room.measure)));
    let blank_lbl = " ".repeat(label_w);
    for (idx, chunk) in wrap_words(text, text_w, room.measure)
        .into_iter()
        .enumerate()
    {
        let mut line = Line::new(Tone::Faint, GUTTER);
        if idx == 0 {
            line.push(Tone::Dim, label);
            line.push(Tone::Dim, &pad_lbl);
        } else {
            line.push(Tone::Dim, &blank_lbl);
        }
        line.push(Tone::Plain, &chunk);
        out.push(line);
    }
}

fn footer(state: &State, room: Room) -> Line {
    let count = state.spec().rows.len();
    let mut hints = Vec::new();
    if count > 1 {
        hints.push("↑↓ move".to_owned());
    }
    let range = match count.min(9) {
        0 | 1 => "SPACE or 1 tick".to_owned(),
        n => format!("SPACE or 1–{n} tick"),
    };
    hints.push(range);
    let enter = match state.ticked_count() {
        0 => "ENTER adds nothing".to_owned(),
        n => format!("ENTER adds {n} ticked"),
    };
    hints.push(enter);
    hints.push("ESC adds nothing".to_owned());
    let mut line = Line::new(Tone::Faint, "└─ ");
    let mut used = cells(&line.text, room.measure);
    for (idx, hint) in hints.iter().enumerate() {
        let sep = if idx == 0 { "" } else { " · " };
        let piece_w = cells(sep, room.measure).saturating_add(cells(hint, room.measure));
        if idx > 0 && used.saturating_add(piece_w) > room.width {
            break;
        }
        line.push(Tone::Dim, sep);
        line.push(Tone::Dim, hint);
        used = used.saturating_add(piece_w);
    }
    line
}

fn wrap_words(text: &str, width: usize, measure: Measure) -> Vec<String> {
    let width = width.max(1);
    let mut rows: Vec<String> = Vec::new();
    let mut row = String::new();
    for word in text.split(' ') {
        let word = escape(word);
        if !row.is_empty()
            && cells(&row, measure)
                .saturating_add(1)
                .saturating_add(cells(&word, measure))
                > width
        {
            rows.push(std::mem::take(&mut row));
        }
        if cells(&word, measure) > width {
            let mut cut = command_rows(&word, width, measure);
            let last = cut.pop().unwrap_or_default();
            rows.append(&mut cut);
            row = last;
            continue;
        }
        if !row.is_empty() {
            row.push(' ');
        }
        row.push_str(&word);
    }
    rows.push(row);
    rows
}
