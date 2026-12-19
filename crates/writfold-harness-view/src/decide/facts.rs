//! The rows a permission box shows between the command and the choices
//! (#547): why, which rung, the folders, what the rung adds and what the
//! command would have had without it. Shown as the agent's words where
//! they are; wrapped, never cut past [`MOST`] rows each.
use super::text::command_rows;
use crate::{
    layout::{self, Room},
    line::{Line, Tone},
    scene::AskRow,
};

/// The most rows one fact takes.
const MOST: usize = 3;

fn facts(ask: &AskRow) -> Vec<(&'static str, String)> {
    let detail = &ask.detail;
    let mut out = Vec::new();
    if let Some((reason, fix)) = &detail.owed {
        out.push(("owed", reason.clone()));
        if let Some(fix) = fix {
            out.push(("next", fix.clone()));
        }
        out.push(("passing it", "does not meet it: the rule still refuses the next call it matches, and the turn does not end settled until it is met".to_owned()));
    }
    if let Some(why) = &detail.why {
        out.push(("why", format!("\"{why}\" (the agent's words)")));
    }
    if !detail.rung.is_empty() {
        out.push(("asks for", detail.rung.clone()));
    }
    if !detail.read.is_empty() {
        out.push(("reads", detail.read.join(", ")));
    }
    if !detail.write.is_empty() {
        out.push(("writes", detail.write.join(", ")));
    }
    if !detail.adds.is_empty() {
        out.push(("adds", detail.adds.clone()));
    }
    if !detail.without.is_empty() {
        out.push(("without it", detail.without.clone()));
    }
    out
}

/// `text` as rows of at most `width` cells, broken between words; a word
/// longer than a row is cut by character.
fn words(text: &str, width: usize, measure: layout::Measure) -> Vec<String> {
    let cells = |word: &str| word.chars().map(measure).sum::<usize>();
    let mut rows: Vec<String> = Vec::new();
    let mut row = String::new();
    for word in text.split(' ') {
        if !row.is_empty() && cells(&row).saturating_add(1).saturating_add(cells(word)) > width {
            rows.push(std::mem::take(&mut row));
        }
        if cells(word) > width {
            let mut cut = command_rows(word, width, measure);
            let last = cut.pop().unwrap_or_default();
            rows.append(&mut cut);
            row = last;
            continue;
        }
        if !row.is_empty() {
            row.push(' ');
        }
        row.push_str(word);
    }
    rows.push(row);
    rows
}

/// The facts as rows, wrapped to the room.
pub(super) fn lines(ask: &AskRow, room: Room) -> Vec<Line> {
    let width = layout::text_width(room).saturating_sub(16).max(1);
    let mut out = Vec::new();
    for (label, text) in facts(ask) {
        let mut rows = words(&text, width, room.measure);
        if rows.len() > MOST {
            rows.truncate(MOST);
            if let Some(last) = rows.last_mut() {
                last.push('…');
            }
        }
        for (index, row) in rows.into_iter().enumerate() {
            let mut line = Line::new(Tone::Faint, "│ ");
            let name = if index == 0 { label } else { "" };
            line.push(Tone::Dim, &format!("{name:<12}"));
            line.push(Tone::Plain, &row);
            out.push(layout::fit_line(line, room));
        }
    }
    out
}

/// How many rows the facts take in this room.
pub fn rows(ask: &AskRow, room: Room) -> usize {
    lines(ask, room).len()
}
