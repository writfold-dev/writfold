//! A table: a header row, a `|---|` row, body rows. It is aligned when it
//! fits; when it does not, its last column wraps inside itself if it has
//! room; otherwise it is not laid out and is shown as written.
use super::{Draw, inline};
use crate::{
    layout::Room,
    line::{Line, Tone},
};

/// The least cells the last column may be wrapped to.
const LAST: usize = 16;
/// The cells between two columns.
const GAP: usize = 2;

/// The cells of `| a | b |`. A `|` in code or after `\` parts nothing.
fn cells(row: &str) -> Vec<&str> {
    let row = row.trim();
    let row = row.strip_prefix('|').unwrap_or(row);
    let (mut out, mut from) = (Vec::new(), 0_usize);
    let (mut code, mut escaped) = (false, false);
    for (at, letter) in row.char_indices() {
        match letter {
            '`' if !escaped => code = !code,
            '|' if !code && !escaped => {
                out.push(row.get(from..at).unwrap_or_default().trim());
                from = at.saturating_add(1);
            }
            _ => {}
        }
        escaped = letter == '\\' && !escaped;
    }
    let rest = row.get(from..).unwrap_or_default().trim();
    if !rest.is_empty() {
        out.push(rest);
    }
    out
}

/// `|---|:--:|`: only dashes, with colons that are read and ignored.
fn parts(row: &str) -> bool {
    let cells = cells(row);
    !cells.is_empty()
        && (cells.iter()).all(|cell| {
            let dashes = cell.trim_matches(':');
            !dashes.is_empty() && dashes.chars().all(|c| c == '-')
        })
}

/// The table's rows, or `None` when the lines are no table, a row has more
/// cells than the header, or it does not fit.
pub(super) fn lay(lines: &[&str], room: Room) -> Option<Vec<Line>> {
    let (header, rest) = lines.split_first()?;
    let (rule, body) = rest.split_first()?;
    let header = cells(header);
    let columns = header.len();
    if !parts(rule) || cells(rule).len() != columns {
        return None;
    }
    let strong = if room.draw == Draw::Full {
        Tone::Strong
    } else {
        Tone::Plain
    };
    let laid = |cells: &[&str], tone: Tone| -> Vec<inline::Laid> {
        (cells.iter())
            .map(|cell| inline::lay(cell, tone, room.draw))
            .collect()
    };
    let mut table = vec![laid(&header, strong)];
    for row in body {
        let row = cells(row);
        if row.len() > columns {
            return None;
        }
        table.push(laid(&row, Tone::Plain));
    }
    let mut widths: Vec<usize> = (0..columns)
        .map(|at| {
            let cells = table.iter().filter_map(|row| row.get(at));
            cells
                .map(|cell| cell.width(room.measure))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let last = widths.pop()?;
    let before: usize = widths.iter().map(|width| width.saturating_add(GAP)).sum();
    let left = room.width.saturating_sub(before);
    if last > left && left < LAST {
        return None;
    }
    widths.push(last.min(left).max(1));
    let mut out = Vec::new();
    for (index, row) in table.iter().enumerate() {
        out.extend(rows(row, &widths, room));
        if index == 0 {
            let rules: Vec<String> = widths.iter().map(|w| "─".repeat(*w)).collect();
            out.push(Line::new(Tone::Faint, rules.join("  ")));
        }
    }
    Some(out)
}

/// One row of the table: as many rows as its last cell needs.
fn rows(row: &[inline::Laid], widths: &[usize], room: Room) -> Vec<Line> {
    let wrapped: Vec<Vec<Line>> = (row.iter().zip(widths))
        .map(|(cell, width)| {
            let room = Room {
                width: *width,
                ..room
            };
            cell.wrap(room).into_iter().map(|(_, line)| line).collect()
        })
        .collect();
    let height = wrapped.iter().map(Vec::len).max().unwrap_or(0);
    let mut out = Vec::new();
    for at in 0..height {
        let mut line = Line::new(Tone::Plain, "");
        // Spaces are written only before a cell, never at a row's end.
        let mut owed = 0_usize;
        for (cell, width) in wrapped.iter().zip(widths) {
            let mut used = 0_usize;
            if let Some(part) = cell.get(at).filter(|part| !part.text.is_empty()) {
                line.push(Tone::Plain, &" ".repeat(std::mem::take(&mut owed)));
                for (tone, text) in part.runs() {
                    line.push(tone, text);
                }
                used = part.text.chars().map(room.measure).sum();
            }
            owed = (owed.saturating_add(*width).saturating_add(GAP)).saturating_sub(used);
        }
        out.push(line);
    }
    out
}
