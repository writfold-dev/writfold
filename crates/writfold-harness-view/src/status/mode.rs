//! The middle column (#1297, #1380): the mode and what it asks, then the
//! model and its effort.
use super::{
    cells::{self, Columns},
    row::{Row, cut},
};
use crate::cells::cells as wide;
use crate::cells::{Draw, Room};
use crate::line::Tone;
use crate::scene::mode::open_head;
use writfold_harness::event::Mode;

/// Open where only a few cells are free.
pub(super) fn open_short(kept: bool) -> &'static str {
    if kept { "sandboxed" } else { "no sandbox" }
}

/// The mode's tone, its uppercase Swiss name and what it asks.
fn said(mode: Mode) -> (Tone, &'static str, &'static str) {
    match mode {
        Mode::Confirm => (Tone::Host, "CONFIRM", "asks before every change"),
        Mode::Auto => (Tone::Good, "AUTO", "asks beyond the work tree"),
        Mode::Flow => (Tone::TabWait, "FLOW", "asks to leave the sandbox"),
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

/// The effort as the line writes it (#1573). One that is sent stands in the
/// colour of its strength. The model's own is quiet: in parentheses where the
/// provider said which it is, else the word `default`.
pub(super) struct Effort {
    tone: Tone,
    word: String,
    own: bool,
}

impl Effort {
    pub(super) fn of(sent: Option<&str>, own: Option<&str>) -> Self {
        let (tone, word) = match (sent, own) {
            (Some(word), _) => (strength(word), word.to_owned()),
            (None, Some(word)) => (Tone::Dim, format!("({word})")),
            (None, None) => (Tone::Dim, "default".to_owned()),
        };
        let own = sent.is_none();
        Effort { tone, word, own }
    }
}

/// The model and, two cells on, its effort. A model that does not fit
/// beside an effort that is sent loses the end of its id. The model's own
/// effort goes first, and the name stays whole: it may take one cell of the
/// space before the shares, and stands one cell from the name where only
/// that fits.
pub(super) fn model(row: &mut Row, (model, effort): (&str, Effort), columns: Columns, room: Room) {
    let (at, end) = columns.model();
    let cells_there = end.saturating_sub(at);
    let name = wide(model, room.measure);
    let word = wide(&effort.word, room.measure);
    let spare = usize::from(effort.own && columns.middle.is_some());
    let fits = |gap: usize| {
        name.saturating_add(gap).saturating_add(word) <= cells_there.saturating_add(spare)
    };
    let gap = match effort.own && !fits(cells::PART) {
        true => 1,
        false => cells::PART,
    };
    let said = !effort.own || fits(gap);
    let kept = match (said, effort.own) {
        // Whole, as it was found to be.
        (true, true) => name,
        (true, false) => cells_there.saturating_sub(word.saturating_add(gap)),
        (false, _) => cells_there,
    };
    let shown = cut(model, kept, room.measure);
    row.to(at);
    row.push(Tone::Strong, &shown);
    if said {
        let after = wide(&shown, room.measure).saturating_add(gap);
        row.to(at.saturating_add(after));
        row.push(effort.tone, &effort.word);
    }
}
