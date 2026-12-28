//! A share of the right column: what is left of the plan, or of the context
//! before it is cut.
use super::{
    cells::{self, Columns, Form, Level},
    row::{Row, cut},
};
use crate::cells::Room;
use crate::cells::cells as wide;
use crate::line::Tone;

/// What is left of something, in percent.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Share {
    pub label: String,
    pub left: u8,
    /// Said at 0% in place of ` left` and the meter, where there is room.
    pub instead: Option<String>,
    /// `instead` says it without the number, at every width with the column.
    pub alone: bool,
}

pub(super) fn tone(level: Level) -> Tone {
    match level {
        Level::Fine => Tone::Plain,
        Level::Low => Tone::Warn,
        Level::Last => Tone::Bad,
    }
}

/// The compact uppercase Swiss label for a share (`WK`, `CTX`, `5H`).
pub(super) fn short_label(label: &str) -> String {
    match label {
        "weekly" | "WK" => "WK".to_owned(),
        "context" | "CTX" => "CTX".to_owned(),
        "5-hour" | "5 hours" | "5H" => "5H".to_owned(),
        other => other.to_ascii_uppercase(),
    }
}

impl Share {
    /// The share from the right column's first cell.
    pub(super) fn draw(&self, row: &mut Row, columns: Columns, room: Room) {
        let level = cells::level(self.left);
        let low = level != Level::Fine;
        let (number, word, lit) = match low {
            true => (tone(level), tone(level), tone(level)),
            false => (Tone::Plain, Tone::Dim, Tone::Amber),
        };
        let label = short_label(&self.label);
        let at = columns.right;
        if self.alone
            && let Some(words) = &self.instead
        {
            // Beside the label where both fit; else alone, a cell into the
            // gutter where the column is one short.
            let cells = wide(words, room.measure);
            if columns.news() >= cells::LABEL.saturating_add(cells) {
                row.to(at);
                row.push(Tone::Dim, &cut(&label, cells::LABEL, room.measure));
                row.to(at.saturating_add(cells::LABEL));
            } else {
                row.to(at.min(columns.edge().saturating_sub(cells)));
            }
            row.push(word, words);
            return;
        }
        row.to(at);
        row.push(Tone::Dim, &cut(&label, cells::LABEL, room.measure));
        row.to(at.saturating_add(cells::LABEL));
        if low {
            row.push(number, "!");
        }
        let percent = format!("{}%", self.left.min(100));
        let end = at
            .saturating_add(cells::LABEL)
            .saturating_add(1)
            .saturating_add(cells::NUMBER);
        // The `!` stays beside the label's end and the number is
        // right-aligned in its cells.
        row.to(end.saturating_sub(wide(&percent, room.measure)));
        row.push(number, &percent);
        let wide_form = columns.form == Form::Wide;
        if self.left == 0
            && wide_form
            && let Some(words) = &self.instead
        {
            row.push(word, &format!(" {words}"));
            return;
        }
        if wide_form {
            let full = cells::lit(self.left);
            row.to(end.saturating_add(cells::BEFORE_METER));
            row.push(lit, &"▪".repeat(full));
            row.push(Tone::Faint, &"▫".repeat(cells::METER.saturating_sub(full)));
        }
    }
}
