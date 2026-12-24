//! The keys on the last row (#1380): `esc` first and always in the same
//! cells, the key in the terminal's own colour and what it does dim. A key
//! shows whole or not at all.
use super::{
    Held, Hint, Pressed,
    cells::{self, Columns},
    row::{Row, cells as wide, cut},
};
use crate::{layout::Room, line::Tone, picker::Key};

/// The order the keys leave in where they do not all fit. At the prompt
/// `ctrl+o output` goes first, then `↓ agents`, then `shift+tab mode`;
/// elsewhere from the right. `esc` never goes.
fn leaving(held: Held, hints: &[&Hint]) -> Vec<usize> {
    let esc = |hint: &Hint| hint.pressed.contains(&Pressed::Interrupt) || hint.keys == "esc";
    let all = (0..hints.len()).rev();
    if !matches!(held, Held::Prompt { .. }) {
        return all
            .filter(|at| hints.get(*at).is_some_and(|h| !esc(h)))
            .collect();
    }
    let order = [
        Pressed::Output,
        Pressed::Pick(Key::Down),
        Pressed::Mode,
        Pressed::Newline,
        Pressed::Clear,
    ];
    (order.iter())
        .filter_map(|pressed| hints.iter().position(|h| h.pressed.contains(pressed)))
        .collect()
}

/// The keys of `held` from `at`, as many as end before `end`.
pub(super) fn draw(
    row: &mut Row,
    held: Held,
    hints: &[Hint],
    (at, end): (usize, usize),
    room: Room,
) {
    let hints: Vec<&Hint> = hints.iter().filter(|hint| !hint.keys.is_empty()).collect();
    let widths: Vec<usize> = (hints.iter().enumerate())
        .map(|(index, hint)| {
            let cells = wide(&hint.text(), room.measure);
            match index == 0 && hint.keys.starts_with("esc") {
                true => cells.max(cells::ESC),
                false => cells,
            }
        })
        .collect();
    let keep = cells::keys(&widths, &leaving(held, &hints), end.saturating_sub(at));
    let mut column = at;
    for ((hint, width), keep) in hints.iter().zip(&widths).zip(keep) {
        if keep {
            row.to(column);
            row.push(Tone::Plain, hint.keys);
            row.push(Tone::Dim, &format!(" {}", hint.does));
            column = column.saturating_add(*width).saturating_add(cells::KEY_GAP);
        }
    }
}

/// The question of a stop and its two keys. It has the row to itself: a
/// name that does not fit is cut before the `?`.
pub(super) fn question(row: &mut Row, asked: &str, hints: &[Hint], columns: Columns, room: Room) {
    let keys = hints.iter().map(|hint| {
        let cells = wide(&hint.text(), room.measure);
        cells.saturating_add(cells::KEY_GAP)
    });
    let taken = keys.fold(cells::LEFT, usize::saturating_add);
    let most = columns.edge().saturating_sub(taken);
    let shown = match asked.strip_suffix('?') {
        Some(stem) if wide(asked, room.measure) > most => {
            let cells = most.saturating_sub((room.measure)('?'));
            format!("{}?", cut(stem, cells, room.measure))
        }
        _ => asked.to_owned(),
    };
    row.to(cells::LEFT);
    row.push(Tone::Accent, &shown);
    let mut column = cells::LEFT.saturating_add(wide(&shown, room.measure));
    for hint in hints {
        column = column.saturating_add(cells::KEY_GAP);
        row.to(column);
        row.push(Tone::Plain, hint.keys);
        row.push(Tone::Dim, &format!(" {}", hint.does));
        column = column.saturating_add(wide(&hint.text(), room.measure));
    }
}
