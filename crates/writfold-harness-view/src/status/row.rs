//! One row of the status line, filled from the left, each part at its cell.
use crate::{
    layout::{self, Measure, Room},
    line::{Line, Tone},
    markdown::Draw,
};

pub(super) struct Row {
    line: Line,
    used: usize,
    measure: Measure,
}

impl Row {
    pub(super) fn new(room: Room) -> Self {
        Row {
            line: Line::new(Tone::Plain, String::new()),
            used: 0,
            measure: room.measure,
        }
    }

    /// Blank cells up to `column`.
    pub(super) fn to(&mut self, column: usize) {
        let blank = column.saturating_sub(self.used);
        self.line.push(Tone::Plain, &" ".repeat(blank));
        self.used = self.used.saturating_add(blank);
    }

    pub(super) fn push(&mut self, tone: Tone, text: &str) {
        self.line.push(tone, text);
        self.used = self.used.saturating_add(cells(text, self.measure));
    }

    /// The row, cut where it would reach past `width` cells.
    pub(super) fn done(self, width: usize) -> Line {
        let room = Room {
            width,
            measure: self.measure,
            draw: Draw::Full,
        };
        layout::fit_line(self.line, room)
    }
}

pub(super) fn cells(text: &str, measure: Measure) -> usize {
    text.chars().map(measure).sum()
}

/// `text` in at most `width` cells, with `…` where it was cut.
pub(super) fn cut(text: &str, width: usize, measure: Measure) -> String {
    let room = Room {
        width,
        measure,
        draw: Draw::Full,
    };
    layout::fit(text, room)
}
