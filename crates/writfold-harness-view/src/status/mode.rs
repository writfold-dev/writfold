//! The middle column (#1297, #1380): the mode and what it asks, then the
//! model and its effort.
use super::{
    cells::{self, Columns},
    row::{Row, cells as wide, cut},
};
use crate::{layout::Room, line::Tone, markdown::Draw};
use writfold_harness::event::Mode;

/// The mode's tone, its name and what it asks.
fn said(mode: Mode) -> (Tone, &'static str, &'static str) {
    match mode {
        Mode::Confirm => (Tone::Host, "confirm", "asks before every change"),
        Mode::Auto => (Tone::Good, "auto", "asks beyond the work tree"),
        Mode::Flow => (Tone::TabWait, "flow", "asks to leave the sandbox"),
        Mode::Open => (Tone::ModeOpen, "OPEN", "no sandbox, nothing is asked"),
    }
}

/// The mode's name in its slot. A mode that asks less than the default
/// stands on a fill, and in brackets where there is no colour.
pub(super) fn name(row: &mut Row, mode: Mode, columns: Columns, room: Room) {
    let (tone, name, _) = said(mode);
    let filled = matches!(mode, Mode::Flow | Mode::Open);
    let shown = match (filled, room.draw) {
        (false, _) => name.to_owned(),
        (true, Draw::Full) => format!(" {name} "),
        (true, _) => format!("[{name}]"),
    };
    row.to(columns.mode_at(filled));
    row.push(tone, &shown);
}

/// What stands beside the name: what the mode asks, or with less room only
/// what it must not leave unsaid. `network`: the network was allowed.
pub(super) fn words(row: &mut Row, mode: Mode, network: bool, columns: Columns) {
    let (tone, words) = match (mode, columns.words()) {
        (Mode::Open, true) => (Tone::Warn, said(mode).2),
        (Mode::Open, false) => (Tone::Warn, "no sandbox"),
        (Mode::Flow, _) if network => (Tone::Plain, "network on"),
        (_, true) => (Tone::Dim, said(mode).2),
        (_, false) => return,
    };
    row.to(columns.words_at());
    row.push(tone, words);
}

/// An effort's tone: the warmer, the stronger.
fn strength(effort: &str) -> Tone {
    match effort {
        "none" | "minimal" | "low" => Tone::Dim,
        "high" => Tone::Amber,
        "xhigh" | "max" => Tone::Accent,
        _ => Tone::Plain,
    }
}

/// The model and, two cells on, its effort. A model that does not fit
/// beside it loses the end of its id.
pub(super) fn model(
    row: &mut Row,
    (model, effort): (&str, Option<&str>),
    columns: Columns,
    room: Room,
) {
    let (at, end) = columns.model();
    let cells_there = end.saturating_sub(at);
    let beside = effort.map_or(0, |effort| {
        wide(effort, room.measure).saturating_add(cells::PART)
    });
    let shown = cut(model, cells_there.saturating_sub(beside), room.measure);
    row.to(at);
    row.push(Tone::Strong, &shown);
    if let Some(effort) = effort {
        let after = wide(&shown, room.measure).saturating_add(cells::PART);
        row.to(at.saturating_add(after));
        row.push(strength(effort), effort);
    }
}
