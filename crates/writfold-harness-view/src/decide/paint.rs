//! The box as rows: its tabs, the open tab's body and the keys that act.
use super::{Box, Tab, WINDOW, facts, foot, permission, query, review, tabs};
use crate::cells::{Room, cells, fit_line};
use crate::{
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
pub(super) struct Page {
    pub room: Room,
    rail: Tone,
    out: Painted,
    /// The blank rows, dropped when the box would not fit.
    gaps: Vec<usize>,
}

impl Page {
    pub fn new(room: Room) -> Self {
        Self::with_rail(room, Tone::Faint)
    }

    pub fn with_rail(room: Room, rail: Tone) -> Self {
        Page {
            room,
            rail,
            out: Painted::default(),
            gaps: Vec::new(),
        }
    }

    pub fn rail(&self) -> Tone {
        self.rail
    }

    /// The cells left for text after the box's gutter and `taken` more.
    pub fn width(&self, taken: usize) -> usize {
        let gutter = self.cells("│  ");
        (self.room.width.saturating_sub(gutter.saturating_add(taken))).max(1)
    }

    pub fn cells(&self, text: &str) -> usize {
        cells(text, self.room.measure)
    }

    pub fn push(&mut self, line: Line) {
        self.out.lines.push(fit_line(line, self.room));
    }

    /// One row behind the gutter.
    pub fn row(&mut self, parts: &[(Tone, &str)]) {
        let mut line = Line::new(self.rail, "│  ");
        for (tone, text) in parts {
            line.push(*tone, text);
        }
        self.push(line);
    }

    /// Hairline divider above choices (`├───...`); ends any danger rail.
    pub fn divider(&mut self) {
        self.rail = Tone::Faint;
        let dashes = self.room.width.saturating_sub(1);
        let mut text = String::with_capacity(dashes.saturating_mul(3).saturating_add(3));
        text.push('├');
        for _ in 0..dashes {
            text.push('─');
        }
        self.push(Line::new(Tone::Faint, text));
    }

    pub fn gap(&mut self) {
        // A part with nothing to say leaves no second blank row.
        if (self.out.lines.len().checked_sub(1)).is_some_and(|last| self.gaps.contains(&last)) {
            return;
        }
        self.gaps.push(self.out.lines.len());
        self.push(Line::new(self.rail, "│"));
    }

    /// A row that can hold the focus: the `at`th of its tab.
    pub fn choice(&mut self, at: usize, focused: bool, parts: &[(Tone, &str)]) {
        let mut line = Line::new(Tone::Faint, "│  ");
        line.push(Tone::Accent, if focused { "▸ " } else { "  " });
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
    fn finish(mut self, most: Option<usize>) -> Painted {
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
            let total = permission::total_rows(ask, self.draft(), room);
            let window = self.window(asks, room, total);
            let first = (self.draft_mut()).is_some_and(|draft| {
                let was_laid = draft.total > 0;
                let first = draft.laid(total, window);
                first && was_laid && draft.seen
            });
            // A wider or taller screen showed the rest.
            if first {
                self.rearm();
            }
        }
        if self.open == Tab::Review {
            let total = review::body(self, asks, &|_| String::new(), room).len();
            let window = self.review_window(total);
            self.review_max = total.saturating_sub(window);
            self.review_window = window;
            self.review_scroll = self.review_scroll.min(self.review_max);
            self.review_end |= self.review_scroll.saturating_add(window) >= total;
        }
    }

    /// How many of the command's `total` rows show at once: what the screen
    /// has left beside everything else in the box, and never fewer than
    /// [`WINDOW`].
    fn window(&mut self, asks: &[AskRow], room: Room, total: usize) -> usize {
        let Some(most) = self.height.map(|height| height.saturating_sub(BELOW)) else {
            return WINDOW;
        };
        // The box with no row of the command: everything else, and the row
        // that counts them.
        let Some(draft) = self.draft_mut() else {
            return WINDOW;
        };
        let held = std::mem::replace(&mut draft.window, 0);
        let around = (self.body(asks, &|_| "main".to_owned(), room))
            .finish(None)
            .lines
            .len();
        if let Some(draft) = self.draft_mut() {
            draft.window = held;
        }
        // With every row shown nothing counts them.
        match around.saturating_sub(1).saturating_add(total) <= most {
            true => total.max(WINDOW),
            false => most.saturating_sub(around).max(WINDOW),
        }
    }

    /// The command was on screen up to the row `end`: in the pager, where
    /// the whole request is read (#1309).
    pub fn read_to(&mut self, end: usize) {
        let first = (self.draft_mut()).is_some_and(|draft| draft.shown_to(end));
        if first {
            self.rearm();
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
        let most = self.height.map(|height| height.saturating_sub(BELOW));
        let painted = self.body(asks, name, room).finish(most);
        crate::cells::assert_frame(&painted.lines, room, &crate::cells::Declared::default());
        painted
    }

    fn body(&self, asks: &[AskRow], name: &dyn Fn(AgentId) -> String, room: Room) -> Page {
        let rail = if self.asked(asks).is_some_and(tabs::danger) {
            Tone::Bad
        } else {
            Tone::Faint
        };
        let mut page = Page::with_rail(room, rail);
        page.push(tabs::row(self, asks, name, room));
        match self.asked(asks) {
            Some(ask) => match &ask.question {
                Some(question) => query::lines(self, ask, question, name, &mut page),
                None => permission::lines(self, ask, name, &mut page),
            },
            None => review::lines(self, asks, name, &mut page),
        }
        page.push(foot::row(self, asks, room));
        page
    }
}
