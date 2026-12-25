//! A folded paste as it is drawn (#1464): one word in the prompt's row, never
//! broken over two, on a fill, and in brackets where the terminal has none.
use crate::editor::{Folded, Pastes};
use writfold_harness_view::layout::Measure;

/// The terminal's columns below which the word drops what it counts in.
const NARROW: usize = 48;

/// The prompt with its folded pastes as words, and where things went.
#[derive(Debug, PartialEq)]
pub(super) struct Composed {
    pub(super) text: String,
    /// The places asked for, as bytes of `text`.
    pub(super) at: Vec<usize>,
    /// Each word's bytes, and whether the cursor is on it.
    pub(super) words: Vec<(usize, usize, bool)>,
}

/// How a word is laid: the terminal's columns, the cells a prompt row holds,
/// and whether a fill can be painted.
#[derive(Clone, Copy)]
pub(super) struct Room {
    pub(super) width: usize,
    pub(super) inner: usize,
    pub(super) fill: bool,
    pub(super) measure: Measure,
}

/// 14652 as `14,652`.
fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && digits.len().saturating_sub(at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The word of `folded`: the fullest form that fits one row. What gives way,
/// in order: what is counted in, the count, the name `paste`.
fn word(folded: &Folded, room: Room) -> String {
    let block = folded.block;
    let (count, unit) = match block.lines {
        0 | 1 => (grouped(block.characters), "characters"),
        lines => (grouped(lines), "lines"),
    };
    let number = block.number;
    let mark = if block.unseen { "! " } else { "" };
    let dot = if room.fill { "·" } else { "-" };
    let whole = format!("{mark}paste {number} {dot} {count} {unit}");
    let short = format!("{mark}paste {number} {dot} {count}");
    let named = format!("{mark}paste {number}");
    let least = format!("{mark}{number}");
    let (open, close) = match (room.fill, folded.on) {
        (true, _) => (" ", " "),
        (false, false) => ("[", "]"),
        (false, true) => (">", "<"),
    };
    let fits = |form: &String| {
        let cells: usize = form.chars().map(room.measure).sum();
        cells.saturating_add(2) <= room.inner
    };
    let wide = (room.width >= NARROW).then_some(whole);
    let form = wide.into_iter().chain([short, named]).find(fits);
    format!("{open}{}{close}", form.unwrap_or(least))
}

/// Put a word in the place of each folded paste of `draft`. A place asked for
/// inside one comes to the word's start.
pub(super) fn compose(draft: &str, pastes: &Pastes, asked: &[usize], room: Room) -> Composed {
    let mut text = String::new();
    let mut at = vec![None; asked.len()];
    let mut words = Vec::new();
    let mut from = 0_usize;
    // The places before `end` of the draft, which starts at `from` and is
    // about to be appended as it is.
    let place = |at: &mut Vec<Option<usize>>, from: usize, end: usize, base: usize| {
        for (to, &ask) in at.iter_mut().zip(asked) {
            if to.is_none() && ask < end {
                *to = Some(base.saturating_add(ask.saturating_sub(from)));
            }
        }
    };
    for folded in &pastes.folded {
        let block = folded.block;
        let Some(before) = draft.get(from..block.from) else {
            continue;
        };
        place(&mut at, from, block.from, text.len());
        text.push_str(before);
        let start = text.len();
        for (to, &ask) in at.iter_mut().zip(asked) {
            if to.is_none() && ask < block.to {
                *to = Some(start);
            }
        }
        text.push_str(&word(folded, room));
        words.push((start, text.len(), folded.on));
        from = block.to;
    }
    let base = text.len();
    place(&mut at, from, usize::MAX, base);
    text.push_str(draft.get(from..).unwrap_or_default());
    let end = text.len();
    Composed {
        at: at.into_iter().map(|at| at.unwrap_or(end)).collect(),
        text,
        words,
    }
}

#[cfg(test)]
mod golden;
#[cfg(test)]
mod tests;
