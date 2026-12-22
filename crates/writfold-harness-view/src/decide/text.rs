//! What a box shows of a command: its bytes, escaped, cut into rows.
use crate::{
    layout::{self, Room},
    line::Fill,
    scene::AskRow,
};

/// Escape what a terminal would act on: control characters and direction
/// overrides are shown as text, so what is read is what runs.
pub fn escape(text: &str) -> String {
    let mut out = String::new();
    for letter in text.chars() {
        match letter {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\u{200e}'
            | '\u{200f}'
            | '\u{061c}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => {
                out.push_str(&format!("\\u{{{:04x}}}", u32::from(letter)));
            }
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out
}

/// The command as rows of at most `width` cells, cut by character.
pub fn command_rows(subject: &str, width: usize, measure: layout::Measure) -> Vec<String> {
    let width = width.max(1);
    let mut rows = vec![String::new()];
    let mut used = 0_usize;
    for letter in escape(subject).chars() {
        let wide = measure(letter);
        if used.saturating_add(wide) > width && used > 0 {
            rows.push(String::new());
            used = 0;
        }
        if let Some(row) = rows.last_mut() {
            row.push(letter);
        }
        used = used.saturating_add(wide);
    }
    rows
}

/// What the box is about, as rows: the command, or an edit's file and then
/// its rows, each keeping its sign's background where it wraps.
pub(super) fn asked_rows(
    ask: &AskRow,
    width: usize,
    measure: layout::Measure,
) -> Vec<(Fill, String)> {
    let filled = |fill: Fill, text: &str| {
        (command_rows(text, width, measure).into_iter()).map(move |row| (fill, row))
    };
    let mut out: Vec<_> = filled(Fill::None, &ask.subject).collect();
    for row in &ask.detail.change {
        let fill = if row.starts_with('-') {
            Fill::Removed
        } else {
            Fill::Added
        };
        out.extend(filled(fill, row));
    }
    out
}

/// How many rows that takes in this room.
pub fn total_rows(ask: &AskRow, room: Room) -> usize {
    let width = layout::text_width(room).saturating_sub(4).max(1);
    // A question's text is its subject, shown without a `$`.
    asked_rows(ask, width, room.measure).len()
}
