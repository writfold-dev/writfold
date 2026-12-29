//! Row-3 session presence word + phrase (#950, #1604, `docs/design/waiting.md`).
use super::{
    cells::Columns,
    row::{Row, cut},
};
use crate::{
    cells::{Room, cells as wide},
    line::Tone,
    presence::Word,
};

/// One-word presence state + operator-facing phrase drawn on row 3 of the
/// status line when a goal is open, a background task runs/ended, or requests
/// ran out. Absent (`None`) on a plain turn with nothing beside it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatusWord {
    pub word: Word,
    pub phrase: String,
}

pub(super) fn word_tone(word: Word) -> Tone {
    match word {
        Word::Working => Tone::Amber,
        Word::Waiting => Tone::Host,
        Word::Asking | Word::Held => Tone::Warn,
        Word::Idle => Tone::Dim,
    }
}

/// Draw `word` and its phrase in `[at, end)` on row 3.
pub(super) fn draw_at(row: &mut Row, status: &StatusWord, (at, end): (usize, usize), room: Room) {
    let space = end.saturating_sub(at);
    let label = status.word.as_str();
    let label_w = wide(label, room.measure);
    if space < label_w {
        return;
    }
    row.to(at);
    row.push(word_tone(status.word), label);
    if status.phrase.is_empty() {
        return;
    }
    let sep = " · ";
    let sep_w = wide(sep, room.measure);
    let rest = space.saturating_sub(label_w).saturating_sub(sep_w);
    if rest < 4 {
        return;
    }
    let shown = cut(&status.phrase, rest, room.measure);
    row.push(Tone::Dim, sep);
    row.push(Tone::Dim, &shown);
}

/// News-slot forms when the terminal is too narrow (`< 60` or short `< 80`)
/// to place the presence word in the middle column.
pub(super) fn news_forms(status: &StatusWord) -> Vec<Vec<(Tone, String)>> {
    let tone = word_tone(status.word);
    let label = status.word.as_str().to_owned();
    if status.phrase.is_empty() {
        return vec![vec![(tone, label)]];
    }
    vec![
        vec![
            (tone, label.clone()),
            (Tone::Dim, format!(" · {}", status.phrase)),
        ],
        vec![(tone, label)],
    ]
}

/// Whether `last` / `single` draws `presence` inline (leaving news alone),
/// and the `(start, end)` cell range for it.
pub(super) fn inline_slot(columns: Columns, prompt_like: bool) -> Option<(usize, usize)> {
    if let Some(middle) = columns.middle {
        return Some((middle, columns.right.saturating_sub(2)));
    }
    if columns.form == super::cells::Form::Two && prompt_like {
        return Some((20, columns.keys_end()));
    }
    if columns.form == super::cells::Form::Row && columns.width >= 80 {
        let start = columns.width.saturating_sub(45);
        return Some((start, columns.right.saturating_sub(2)));
    }
    None
}
