//! A table: a header row, a `|---|` row, body rows, drawn with a grid
//! between its columns. When it does not fit at its natural widths the
//! columns share the width and a cell wraps inside its own; when even a
//! least share for each does not fit, it is not laid out.
use super::inline;
use crate::cells::{Draw, Room, cells};
use crate::line::{Line, Tone};

/// The cells a column keeps, or its natural width if that is less.
const LEAST: usize = 8;
/// The cells between two columns: a space, the bar, a space.
const GAP: usize = 3;

#[derive(Clone, Copy)]
enum Align {
    Left,
    Centre,
    Right,
}

/// The cells of `| a | b |`. A `|` in code or after `\` parts nothing.
fn split_cells(row: &str) -> Vec<&str> {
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

/// `|---|:-:|--:|`: each column's alignment, or `None` for another row.
fn aligns(row: &str) -> Option<Vec<Align>> {
    let cells = split_cells(row);
    let one = |cell: &&str| {
        let dashes = cell.trim_matches(':');
        let align = match (cell.starts_with(':'), cell.ends_with(':')) {
            (true, true) => Align::Centre,
            (false, true) => Align::Right,
            _ => Align::Left,
        };
        (!dashes.is_empty() && dashes.chars().all(|c| c == '-')).then_some(align)
    };
    if cells.is_empty() {
        return None;
    }
    cells.iter().map(one).collect()
}

/// The columns' widths in `room` cells: the natural ones when they fit,
/// else the least of each and the rest shared by what each still needs.
/// `None` when the least do not fit.
fn share(natural: &[usize], room: usize) -> Option<Vec<usize>> {
    if natural.iter().sum::<usize>() <= room {
        return Some(natural.to_vec());
    }
    let mut widths: Vec<usize> = natural.iter().map(|w| (*w).min(LEAST)).collect();
    let left = room.checked_sub(widths.iter().sum())?;
    let needs: Vec<usize> = (natural.iter().zip(&widths))
        .map(|(natural, least)| natural.saturating_sub(*least))
        .collect();
    let total = needs.iter().sum::<usize>().max(1);
    let mut spare = left;
    // The cells the division leaves go to the largest remainders.
    let mut rest = Vec::new();
    for (at, (width, need)) in widths.iter_mut().zip(&needs).enumerate() {
        let due = left.saturating_mul(*need);
        *width = width.saturating_add(due.div_euclid(total));
        spare = spare.saturating_sub(due.div_euclid(total));
        rest.push((due.rem_euclid(total), at));
    }
    rest.sort_by_key(|(part, at)| (std::cmp::Reverse(*part), *at));
    for (_, at) in rest.into_iter().take(spare) {
        if let Some(width) = widths.get_mut(at) {
            *width = width.saturating_add(1);
        }
    }
    Some(widths)
}

/// The table's rows, or `None` when the lines are no table, a row has more
/// cells than the header, or it does not fit.
pub(super) fn lay(lines: &[&str], room: Room) -> Option<Vec<Line>> {
    let (header, rest) = lines.split_first()?;
    let (rule, body) = rest.split_first()?;
    let header = split_cells(header);
    let columns = header.len();
    let aligns = aligns(rule).filter(|aligns| aligns.len() == columns)?;
    let full = room.draw == Draw::Full;
    let strong = if full { Tone::Strong } else { Tone::Plain };
    let laid = |cells: &[&str], tone: Tone| -> Vec<inline::Laid> {
        (cells.iter())
            .map(|cell| inline::lay(cell, tone, room.draw))
            .collect()
    };
    let mut table = vec![laid(&header, strong)];
    for row in body {
        let row = split_cells(row);
        if row.len() > columns {
            return None;
        }
        table.push(laid(&row, Tone::Plain));
    }
    let natural: Vec<usize> = (0..columns)
        .map(|at| {
            let cells = table.iter().filter_map(|row| row.get(at));
            let widest = cells.map(|cell| cell.width(room.measure)).max();
            widest.unwrap_or(0).max(1)
        })
        .collect();
    let gaps = columns.saturating_sub(1).saturating_mul(GAP);
    let widths = share(&natural, room.width.checked_sub(gaps)?)?;
    let rows: Vec<Vec<Line>> = (table.iter())
        .map(|row| physical(row, &widths, &aligns, room))
        .collect();
    let (dash, cross) = if full {
        ("─", "─┼─")
    } else {
        ("-", "-+-")
    };
    let dashes: Vec<String> = widths.iter().map(|w| dash.repeat(*w)).collect();
    let between = Line::new(Tone::Faint, dashes.join(cross));
    let wrapped = rows.iter().any(|row| row.len() > 1);
    let mut out = Vec::new();
    for (index, row) in rows.into_iter().enumerate() {
        // A wrapped cell is not read as a new row.
        if index == 1 || (index > 1 && wrapped) {
            out.push(between.clone());
        }
        out.extend(row);
    }
    if table.len() == 1 {
        out.push(between);
    }
    Some(out)
}

/// One row of the table: as many rows as its tallest cell needs.
fn physical(row: &[inline::Laid], widths: &[usize], aligns: &[Align], room: Room) -> Vec<Line> {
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
    let bar = if room.draw == Draw::Full { "│" } else { "|" };
    let mut out = Vec::new();
    for at in 0..height {
        let mut line = Line::new(Tone::Plain, "");
        // Spaces are written only before something, never at a row's end.
        let mut owed = 0_usize;
        for (column, (width, align)) in widths.iter().zip(aligns).enumerate() {
            if column > 0 {
                line.push(Tone::Plain, &" ".repeat(owed.saturating_add(1)));
                line.push(Tone::Faint, bar);
                owed = 1;
            }
            let part = wrapped.get(column).and_then(|cell| cell.get(at));
            let Some(part) = part.filter(|part| !part.text.is_empty()) else {
                owed = owed.saturating_add(*width);
                continue;
            };
            let used: usize = cells(&part.text, room.measure);
            let free = width.saturating_sub(used);
            let before = match align {
                Align::Left => 0,
                Align::Centre => free.div_euclid(2),
                Align::Right => free,
            };
            line.push(Tone::Plain, &" ".repeat(owed.saturating_add(before)));
            for (tone, text) in part.runs() {
                line.push(tone, text);
            }
            owed = free.saturating_sub(before);
        }
        out.push(line);
    }
    out
}
