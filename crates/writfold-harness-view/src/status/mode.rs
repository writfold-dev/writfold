//! The middle column (#1297, #1380): the mode and what it asks, then the
//! model and its effort.
use super::{
    cells::{self, Columns},
    row::{Row, cells as wide, cut},
};
use crate::scene::mode::open_head;
use crate::{layout::Room, line::Tone, markdown::Draw};
use writfold_harness::event::Mode;

/// Open where only a few cells are free.
pub(super) fn open_short(kept: bool) -> &'static str {
    if kept { "sandboxed" } else { "no sandbox" }
}

/// The mode's tone, its name and what it asks.
fn said(mode: Mode) -> (Tone, &'static str, &'static str) {
    match mode {
        Mode::Confirm => (Tone::Host, "confirm", "asks before every change"),
        Mode::Auto => (Tone::Good, "auto", "asks beyond the work tree"),
        Mode::Flow => (Tone::TabWait, "flow", "asks to leave the sandbox"),
        Mode::Open => (Tone::ModeOpen, "OPEN", open_head(false)),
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
/// `kept`: open keeps commands in the sandbox.
pub(super) fn words(row: &mut Row, (mode, network, kept): (Mode, bool, bool), columns: Columns) {
    let (tone, words) = match (mode, columns.words()) {
        (Mode::Open, true) => (Tone::Warn, open_head(kept)),
        (Mode::Open, false) => (Tone::Warn, open_short(kept)),
        // Both where they fit before the shares; narrow, what was allowed.
        (Mode::Flow, full) if network => {
            const BOTH: &str = "network on · asks to leave the sandbox";
            let room = columns.right.saturating_sub(columns.words_at());
            let both = full && BOTH.chars().count() < room;
            (Tone::Plain, if both { BOTH } else { "network on" })
        }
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
