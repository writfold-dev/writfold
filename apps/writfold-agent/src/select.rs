//! What the mouse selects (#873, #953): from a press to where the pointer
//! is, in rows of whatever is shown, and the text a copy of it takes. A copy
//! holds the text and not the chrome: the layout says of each row which
//! bytes are its own and how the row joins the one above.
use std::ops::Range;
use writfold_harness_view::{
    layout::Measure,
    line::{Join, Line},
    tab,
};

/// A place: a row, and a cell in it.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Spot {
    pub row: usize,
    pub cell: usize,
}

/// What a press takes with it: one cell, a word or a line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unit {
    Cell,
    Word,
    Line,
}

#[derive(Clone, Copy, Debug)]
pub struct Selection {
    from: Spot,
    to: Spot,
    unit: Unit,
}

impl Selection {
    pub fn at(spot: Spot, unit: Unit) -> Self {
        Selection {
            from: spot,
            to: spot,
            unit,
        }
    }

    /// The pointer is at `spot` now.
    pub fn reach(&mut self, spot: Spot) {
        self.to = spot;
    }

    fn ends(&self) -> (Spot, Spot) {
        (self.from.min(self.to), self.from.max(self.to))
    }

    /// The cells of row `index` that are selected: none of the layout's own.
    pub fn cells(&self, index: usize, line: &Line, measure: Measure) -> Option<Range<usize>> {
        // A press that did not move selects nothing.
        if self.unit == Unit::Cell && self.from == self.to {
            return None;
        }
        let (first, last) = self.ends();
        if index < first.row || index > last.row || line.joins == Join::Added {
            return None;
        }
        let text = &line.text;
        let width = text.chars().map(measure).sum::<usize>();
        let (mut from, mut to) = (0, width);
        if self.unit != Unit::Line {
            if index == first.row {
                from = first.cell;
            }
            if index == last.row {
                to = last.cell.saturating_add(1);
            }
        }
        if self.unit == Unit::Word {
            if index == first.row {
                from = word(text, first.cell, measure).start;
            }
            if index == last.row {
                to = word(text, last.cell, measure).end;
            }
        }
        let chrome = text.get(..line.chrome).unwrap_or(text);
        let from = from.max(chrome.chars().map(measure).sum());
        let to = to.min(width);
        (from < to).then_some(from..to)
    }

    /// The selected text, `row` giving each row: the layout's line ends are
    /// undone and its chrome left out. `None` when nothing is selected.
    pub fn text<'a>(
        &self,
        row: impl Fn(usize) -> Option<&'a Line>,
        measure: Measure,
    ) -> Option<String> {
        let (first, last) = self.ends();
        let mut out: Option<String> = None;
        for index in first.row..=last.row {
            let Some(line) = row(index).filter(|line| line.joins != Join::Added) else {
                continue;
            };
            let cells = self.cells(index, line, measure);
            // An end that reaches only a gutter takes no line of its own.
            let drawn = line.chrome > 0 && cells.is_none();
            if drawn && (index == first.row || index == last.row) {
                continue;
            }
            let part = cells.map_or_else(String::new, |cells| slice(&line.text, &cells, measure));
            match out.as_mut() {
                None => out = Some(part),
                Some(out) => {
                    out.push_str(match line.joins {
                        Join::Break | Join::Added => "\n",
                        Join::Space => " ",
                        Join::Cut => "",
                    });
                    out.push_str(&part);
                }
            }
        }
        out.map(|text| tab::restored(&text))
            .filter(|text| !text.trim().is_empty())
    }
}

/// The part of `text` that covers `cells`. A wide letter counts where it
/// begins.
pub fn slice(text: &str, cells: &Range<usize>, measure: Measure) -> String {
    let mut at = 0_usize;
    let mut out = String::new();
    for letter in text.chars() {
        let wide = measure(letter);
        let inside = if wide == 0 {
            !out.is_empty() && at <= cells.end
        } else {
            cells.contains(&at)
        };
        if inside {
            out.push(letter);
        }
        at = at.saturating_add(wide);
    }
    out
}

/// The cells of the word at `cell`: a path, a flag or a name is one word.
/// A cell between words is itself.
fn word(text: &str, cell: usize, measure: Measure) -> Range<usize> {
    let part = |letter: char| letter.is_alphanumeric() || "_-./~+@%#=:".contains(letter);
    let mut at = 0_usize;
    let mut start = None;
    for letter in text.chars() {
        let end = at.saturating_add(measure(letter));
        if part(letter) {
            start.get_or_insert(at);
        } else {
            if let Some(from) = start.take().filter(|_| cell < at) {
                return from..at;
            }
            if cell < end {
                return at..end;
            }
        }
        at = end;
    }
    match start {
        Some(from) if cell < at => from..at,
        _ => cell..cell.saturating_add(1),
    }
}

/// Whatever the mouse can select in: the full screen's transcript, the
/// pager, an opened agent and `/usage`.
pub trait Picking {
    /// A press on a screen row and cell starts a selection. False where
    /// there is nothing to select.
    fn press(&mut self, at: (usize, usize), unit: Unit) -> bool;
    /// The pointer moved with the button down.
    fn drag(&mut self, at: (usize, usize));
    /// Drop the selection. True when there was one.
    fn unpick(&mut self) -> bool;
    /// The selected text.
    fn picked(&self, measure: Measure) -> Option<String>;
}

/// A window over rows that a selection is made in: the pager's rows and the
/// body of `/usage`. The full screen's transcript is its own.
#[derive(Debug, Default)]
pub struct Pane {
    rows: Vec<Line>,
    /// The screen row of the first row shown, and how many are.
    at: usize,
    page: usize,
    /// The first row shown.
    top: usize,
    picked: Option<Selection>,
}

impl Pane {
    /// What was just painted.
    pub fn painted(&mut self, rows: Vec<Line>, (at, page): (usize, usize), top: usize) {
        (self.rows, self.at, self.page, self.top) = (rows, at, page, top);
    }

    pub fn rows(&self) -> &[Line] {
        &self.rows
    }

    pub fn page(&self) -> usize {
        self.page
    }

    /// The first row shown.
    pub fn top(&self) -> usize {
        self.top
    }

    /// The row a screen row shows.
    fn row_at(&self, screen: usize) -> Option<usize> {
        let shown = screen.checked_sub(self.at).filter(|row| *row < self.page)?;
        Some(self.top.saturating_add(shown)).filter(|row| *row < self.rows.len())
    }

    /// A press on the screen starts a selection there. False outside the
    /// rows.
    pub fn press(&mut self, (row, cell): (usize, usize), unit: Unit) -> bool {
        self.picked = self
            .row_at(row)
            .map(|row| Selection::at(Spot { row, cell }, unit));
        self.picked.is_some()
    }

    /// The pointer moved with the button down. Past the first or last row
    /// shown it takes the window along: `scroll` moves it, up or not, and
    /// says which row is then first.
    pub fn drag(&mut self, (row, cell): (usize, usize), scroll: impl FnOnce(bool) -> usize) {
        if self.picked.is_none() {
            return;
        }
        let under = self.at.saturating_add(self.page);
        if row == 0 || row < self.at {
            self.top = scroll(true);
        } else if row >= under {
            self.top = scroll(false);
        }
        let shown = row.saturating_sub(self.at).min(self.page.saturating_sub(1));
        let row = (self.top.saturating_add(shown)).min(self.rows.len().saturating_sub(1));
        if let Some(picked) = self.picked.as_mut() {
            picked.reach(Spot { row, cell });
        }
    }

    pub fn unpick(&mut self) -> bool {
        self.picked.take().is_some()
    }

    /// The selected cells of row `index`.
    pub fn cells(&self, index: usize, measure: Measure) -> Option<Range<usize>> {
        let line = self.rows.get(index)?;
        self.picked?.cells(index, line, measure)
    }

    pub fn text(&self, measure: Measure) -> Option<String> {
        self.picked?.text(|index| self.rows.get(index), measure)
    }
}

#[cfg(test)]
mod tests;
