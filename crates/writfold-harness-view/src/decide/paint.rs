//! The box as rows: its tabs, the open tab's body and the keys that act.
use super::{Box, Tab, facts, foot, permission, query, review, tabs};
use crate::{
    layout::{self, Room},
    line::{Fill, Line, Tone},
    scene::AskRow,
};
use writfold_harness::id::AgentId;

/// The box as painted.
#[derive(Clone, Debug, Default)]
pub struct Painted {
    pub lines: Vec<Line>,
    /// (line, row of the open tab) for each row a press can name.
    pub hits: Vec<(usize, usize)>,
}

/// The rows being laid out.
pub(crate) struct Page {
    pub room: Room,
    out: Painted,
    /// The blank rows, dropped when the box would not fit.
    gaps: Vec<usize>,
}

impl Page {
    pub fn new(room: Room) -> Self {
        Page {
            room,
            out: Painted::default(),
            gaps: Vec::new(),
        }
    }

    /// The cells left for text after the box's gutter and `taken` more.
    pub fn width(&self, taken: usize) -> usize {
        let gutter = self.cells("│  ");
        (self.room.width.saturating_sub(gutter.saturating_add(taken))).max(1)
    }

    pub fn cells(&self, text: &str) -> usize {
        text.chars().map(self.room.measure).sum()
    }

    pub fn push(&mut self, line: Line) {
        self.out.lines.push(layout::fit_line(line, self.room));
    }

    /// One row behind the gutter.
    pub fn row(&mut self, parts: &[(Tone, &str)]) {
        let mut line = Line::new(Tone::Faint, "│  ");
        for (tone, text) in parts {
            line.push(*tone, text);
        }
        self.push(line);
    }

    pub fn gap(&mut self) {
        // A part with nothing to say leaves no second blank row.
        if (self.out.lines.len().checked_sub(1)).is_some_and(|last| self.gaps.contains(&last)) {
            return;
        }
        self.gaps.push(self.out.lines.len());
        self.push(Line::new(Tone::Faint, "│"));
    }

    /// A row that can hold the focus: the `at`th of its tab.
    pub fn choice(&mut self, at: usize, focused: bool, parts: &[(Tone, &str)]) {
        let mut line = Line::new(Tone::Faint, "│  ");
        line.push(Tone::Accent, if focused { "❯ " } else { "  " });
        for (tone, text) in parts {
            line.push(*tone, text);
        }
        if focused {
            line = line.filled(Fill::Focus);
        }
        self.out.hits.push((self.out.lines.len(), at));
        self.push(line);
    }

    /// A choice whose words wrap under their own column.
    pub fn choice_text(
        &mut self,
        at: usize,
        focused: bool,
        head: &[(Tone, &str)],
        (tone, text): (Tone, &str),
    ) {
        let before: usize = head.iter().map(|(_, part)| self.cells(part)).sum();
        let width = self.width(before.saturating_add(2));
        let mut rows = facts::words(text, width, self.room.measure).into_iter();
        let first = rows.next().unwrap_or_default();
        let parts: Vec<(Tone, &str)> = head.iter().copied().chain([(tone, &*first)]).collect();
        self.choice(at, focused, &parts);
        let pad = " ".repeat(before.saturating_add(2));
        for row in rows {
            self.row(&[(tone, &pad), (tone, &row)]);
        }
    }

    /// The rows, without the blank ones when more than `most`.
    pub(crate) fn finish(mut self, most: Option<usize>) -> Painted {
        if most.is_some_and(|most| self.out.lines.len() > most) {
            for &gap in self.gaps.iter().rev() {
                self.out.lines.remove(gap);
                for hit in &mut self.out.hits {
                    if hit.0 > gap {
                        hit.0 = hit.0.saturating_sub(1);
                    }
                }
            }
        }
        self.out
    }
}

/// The rows a terminal keeps for the status box under the decision box.
const BELOW: usize = 5;

impl Box {
    /// Tell the box how its rows fall in this room: what of a command, or
    /// of Review, has been on screen follows from it.
    pub fn laid(&mut self, asks: &[AskRow], room: Room) {
        if let Some(ask) = self.asked(asks) {
            let total = permission::total_rows(ask, room);
            if let Some(draft) = self.draft_mut() {
                draft.laid(total);
            }
        }
        if self.open == Tab::Review {
            let total = review::body(self, asks, &|_| String::new(), room).len();
            let window = self.review_window(total);
            self.review_max = total.saturating_sub(window);
            self.review_scroll = self.review_scroll.min(self.review_max);
            self.review_end |= self.review_scroll.saturating_add(window) >= total;
        }
    }

    /// How many of Review's `total` rows show at once.
    pub(super) fn review_window(&self, total: usize) -> usize {
        let around = BELOW.saturating_add(8);
        (self.height).map_or(total, |height| height.saturating_sub(around).max(4))
    }

    pub(super) fn review_at(&self) -> usize {
        self.review_scroll
    }

    pub(super) fn review_read(&self) -> bool {
        self.review_end
    }

    /// The box's rows. `name` gives an agent's address.
    pub fn paint(&self, asks: &[AskRow], name: &dyn Fn(AgentId) -> String, room: Room) -> Painted {
        let mut page = Page::new(room);
        page.push(tabs::row(self, asks, name, room));
        page.gap();
        match self.asked(asks) {
            Some(ask) => match &ask.question {
                Some(question) => query::lines(self, ask, question, name, &mut page),
                None => permission::lines(self, ask, name, &mut page),
            },
            None => review::lines(self, asks, name, &mut page),
        }
        page.gap();
        page.push(foot::row(self, asks, room));
        page.finish(self.height.map(|height| height.saturating_sub(BELOW)))
    }
}
