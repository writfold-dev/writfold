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

/// Whether `label` names a child's provider beside its window (e.g. `beta 5 h`),
/// which is drawn in full when amber or red (#1126).
pub(super) fn is_child_provider(label: &str) -> bool {
    let Some((head, _)) = label.split_once(' ') else {
        return false;
    };
    !head.is_empty() && !head.chars().all(|c| c.is_ascii_digit())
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
        if low && is_child_provider(&self.label) {
            let text = if self.left == 0
                && let Some(words) = &self.instead
            {
                format!("{} 0% left, {words}", self.label)
            } else {
                format!("{} {}% left", self.label, self.left.min(100))
            };
            let fitted = cut(&text, columns.news(), room.measure);
            let start = columns
                .edge()
                .saturating_sub(wide(&fitted, room.measure))
                .max(columns.right);
            row.to(start);
            row.push(number, &fitted);
            return;
        }
        let label = short_label(&self.label);
        let at = columns.share_at();
        if self.alone
            && let Some(words) = &self.instead
        {
            // Flush-right beside the label where both fit in the right column;
            // else alone, flush-right into the gutter where the column is short.
            let cells = wide(words, room.measure);
            let with_label = cells::LABEL.saturating_add(cells);
            if columns.news() >= with_label {
                let start = columns.edge().saturating_sub(with_label).max(columns.right);
                row.to(start);
                row.push(Tone::Dim, &cut(&label, cells::LABEL, room.measure));
                row.to(start.saturating_add(cells::LABEL));
            } else {
                let start = columns.edge().saturating_sub(cells);
                row.to(columns.right.min(start));
            }
            row.push(word, words);
            return;
        }
        let wide_form = columns.form == Form::Wide;
        let zero_words = self
            .instead
            .as_deref()
            .filter(|_| self.left == 0 && wide_form);
        row.to(at);
        row.push(Tone::Dim, &cut(&label, cells::LABEL, room.measure));
        row.to(at.saturating_add(cells::LABEL));
        if low {
            row.push(number, "!");
        }
        if let Some(words) = zero_words {
            row.push(number, "0%");
            let used = cells::LABEL
                .saturating_add(1)
                .saturating_add(2)
                .saturating_add(1);
            let budget = columns.edge().saturating_sub(at.saturating_add(used));
            row.push(word, &format!(" {}", cut(words, budget, room.measure)));
            return;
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
        if wide_form {
            let full = cells::lit(self.left);
            row.to(end.saturating_add(cells::BEFORE_METER));
            row.push(lit, &"▪".repeat(full));
            row.push(Tone::Faint, &"▫".repeat(cells::METER.saturating_sub(full)));
        }
    }
}
