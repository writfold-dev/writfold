//! The keys on the last row (#1380): `esc` first and always in the same
//! cells, the key in the terminal's own colour and what it does dim. A key
//! shows whole or not at all.
use super::{
    Hint, Pressed,
    cells::{self, Columns},
    row::{Row, cut},
};
use crate::cells::Room;
use crate::cells::cells as wide;
use crate::{line::Tone, picker::Key};
use std::borrow::Cow;

/// The keys that go first at the prompt, in this order, where they do not
/// all fit: `ctrl+o output`, then `↓ agents`, then `shift+tab mode`.
pub(super) const PROMPT: [Pressed; 5] = [
    Pressed::Output,
    Pressed::Pick(Key::Down),
    Pressed::Mode,
    Pressed::Newline,
    Pressed::Clear,
];

fn is_esc(keys: &str) -> bool {
    keys.starts_with("esc") || keys.starts_with("ESC")
}

/// The order the keys leave in: those of `first`, then the rest from the
/// right. `esc` never goes.
fn leaving(first: &[Pressed], hints: &[&Hint]) -> Vec<usize> {
    let esc = |hint: &Hint| hint.pressed.contains(&Pressed::Interrupt) || is_esc(hint.keys);
    let mut order = Vec::with_capacity(hints.len());
    for pressed in first {
        if let Some(at) = hints.iter().position(|h| h.pressed.contains(pressed)) {
            order.push(at);
        }
    }
    for at in (0..hints.len()).rev() {
        if hints.get(at).is_some_and(|h| !esc(h)) && !order.contains(&at) {
            order.push(at);
        }
    }
    order
}

/// A key as the terminal can show it: a terminal without UTF-8 has no one
/// cell for the two arrows.
fn written(hint: &Hint, room: Room) -> Cow<'_, str> {
    match (room.measure)('→') {
        1 => Cow::Borrowed(hint.keys),
        _ if hint.keys.contains("←→") => Cow::Owned(hint.keys.replace("←→", "left/right")),
        _ => Cow::Borrowed(hint.keys),
    }
}

/// `hints` from `at`, as many as end before `end`; those of `first` leave
/// first.
pub(super) fn draw(
    row: &mut Row,
    hints: &[Hint],
    first: &[Pressed],
    (at, end): (usize, usize),
    room: Room,
) {
    let hints: Vec<&Hint> = hints.iter().filter(|hint| !hint.keys.is_empty()).collect();
    let shown: Vec<Cow<'_, str>> = hints.iter().map(|hint| written(hint, room)).collect();
    let order = leaving(first, &hints);
    let mut parts_stack = [cells::fixed(0, 0, 0, false); 16];
    let parts_vec: Vec<_>;
    let parts: &[writfold_cells::row::Part] = if hints.len() <= parts_stack.len() {
        for (index, (hint, keys)) in hints.iter().zip(&shown).enumerate() {
            if let Some(slot) = parts_stack.get_mut(index) {
                *slot = hint_part(index, hint, keys, &order, room);
            }
        }
        parts_stack.get(..hints.len()).unwrap_or(&[])
    } else {
        parts_vec = (hints.iter().zip(&shown).enumerate())
            .map(|(index, (hint, keys))| hint_part(index, hint, keys, &order, room))
            .collect();
        &parts_vec
    };
    for ((hint, keys), span) in hints
        .iter()
        .zip(&shown)
        .zip(writfold_cells::row::place(end.saturating_sub(at), parts))
    {
        if let Some(span) = span {
            row.to(at.saturating_add(span.start));
            row.push(Tone::Plain, keys);
            row.push(Tone::Dim, " ");
            row.push(Tone::Dim, hint.does);
        }
    }
}

fn hint_part(
    index: usize,
    hint: &Hint,
    keys: &str,
    order: &[usize],
    room: Room,
) -> writfold_cells::row::Part {
    let w = wide(keys, room.measure)
        .saturating_add(1)
        .saturating_add(wide(hint.does, room.measure));
    let w = if index == 0 && is_esc(keys) {
        w.max(cells::ESC)
    } else {
        w
    };
    let rank = order.iter().position(|at| *at == index);
    let r = rank.and_then(|r| u8::try_from(r).ok()).unwrap_or(u8::MAX);
    cells::fixed(w, cells::KEY_GAP, r, rank.is_none())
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
