//! What a box shows of a command: its bytes, escaped, cut into rows. A line
//! break of the command's own is a new row; a row that only goes on from
//! the one above says so, so the two are never confused and a written
//! `\n` stays what it is.
use crate::{layout, line::Fill, scene::AskRow};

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

/// One row of what is asked about.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandRow {
    /// It goes on from the row above: no line break between them.
    pub wrapped: bool,
    /// A diff's sign keeps its background.
    pub fill: Fill,
    pub text: String,
}

/// `subject` as rows of at most `width` cells: a new row at each of its
/// line breaks, and a wrapped one where a line is longer than the row.
pub fn command_lines(subject: &str, width: usize, measure: layout::Measure) -> Vec<CommandRow> {
    let width = width.max(1);
    let row = |wrapped| CommandRow {
        wrapped,
        fill: Fill::None,
        text: String::new(),
    };
    let mut rows = Vec::new();
    for line in subject.split('\n') {
        let mut last = row(false);
        let mut used = 0_usize;
        for letter in escape(line).chars() {
            let wide = measure(letter);
            if used.saturating_add(wide) > width && used > 0 {
                rows.push(std::mem::replace(&mut last, row(true)));
                used = 0;
            }
            last.text.push(letter);
            used = used.saturating_add(wide);
        }
        rows.push(last);
    }
    rows
}

/// The rows' texts alone.
pub fn command_rows(subject: &str, width: usize, measure: layout::Measure) -> Vec<String> {
    (command_lines(subject, width, measure).into_iter())
        .map(|row| row.text)
        .collect()
}

/// What the box is about, as rows: the command, or an edit's file and then
/// its rows, each keeping its sign's background where it wraps.
pub(super) fn asked_rows(ask: &AskRow, width: usize, measure: layout::Measure) -> Vec<CommandRow> {
    let mut out = command_lines(&ask.subject, width, measure);
    for change in &ask.detail.change {
        // A commit's message is not a change to a file.
        let fill = if ask.detail.commit.is_some() {
            Fill::None
        } else if change.starts_with('-') {
            Fill::Removed
        } else {
            Fill::Added
        };
        let rows = command_lines(change, width, measure).into_iter();
        out.extend(rows.map(|row| CommandRow { fill, ..row }));
    }
    out
}
