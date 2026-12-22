//! The full screen (#873): the transcript scrolls in a window over the
//! prompt, which stays on the last rows. [`Full`] is its state and
//! arithmetic and writes nothing: [`Full::view`] says what each row of the
//! screen holds. [`Page`] writes the rows that changed.
//!
//! A selection is kept in transcript rows, not screen rows, so it stays on
//! its text while the window moves or more arrives.
use crate::{
    cursor::{HIDE_CURSOR, SHOW_CURSOR},
    inline::{self, BEGIN, CLEAR_ROW, END},
    theme::Theme,
};
use std::ops::Range;
use writfold_harness_view::{
    layout::Measure,
    line::{Line, Tone},
    live::Frame,
};

/// Rows the wheel moves.
pub const WHEEL: usize = 3;

/// A place in the transcript: a row, and a cell in it.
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
struct Selection {
    from: Spot,
    to: Spot,
    unit: Unit,
}

/// How the window moves.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Move {
    Up(usize),
    Down(usize),
    HalfUp,
    HalfDown,
    Top,
    End,
}

/// One row of the screen: its line, and the cells of it that are selected.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Shown {
    pub line: Option<Line>,
    pub picked: Option<Range<usize>>,
}

#[derive(Debug, Default)]
pub struct Full {
    /// The closed blocks' rows, then the open ones'.
    kept: Vec<Line>,
    open: Vec<Line>,
    /// The rows fixed at the bottom.
    chrome: Vec<Line>,
    height: usize,
    /// The first row shown once the operator scrolled up, and how many rows
    /// there were then. `None` follows the end.
    held: Option<(usize, usize)>,
    selection: Option<Selection>,
}

impl Full {
    /// Forget the rows: they are laid out again at another width. Where the
    /// operator was is a row of the old layout, so the end is shown.
    pub fn clear(&mut self) {
        self.kept.clear();
        self.open.clear();
        self.held = None;
        self.selection = None;
    }

    /// The next frame's rows.
    pub fn set(&mut self, commit: Vec<Line>, open: Vec<Line>, chrome: Vec<Line>, height: usize) {
        self.kept.extend(commit);
        self.open = open;
        self.chrome = chrome;
        self.height = height;
    }

    fn total(&self) -> usize {
        self.kept.len().saturating_add(self.open.len())
    }

    fn row(&self, index: usize) -> Option<&Line> {
        match index.checked_sub(self.kept.len()) {
            None => self.kept.get(index),
            Some(open) => self.open.get(open),
        }
    }

    /// Rows for the transcript: what the chrome leaves, one at least.
    fn page(&self) -> usize {
        self.height.saturating_sub(self.chrome.len()).max(1)
    }

    fn last_top(&self) -> usize {
        self.total().saturating_sub(self.page())
    }

    /// The first transcript row on the screen.
    fn top(&self) -> usize {
        self.held
            .map_or(self.last_top(), |(top, _)| top.min(self.last_top()))
    }

    /// Whether the end is in sight and followed.
    #[cfg(test)]
    pub fn follows(&self) -> bool {
        self.held.is_none()
    }

    /// Move the window. Reaching the end follows it again.
    pub fn moved(&mut self, by: Move) {
        let half = self.page().div_euclid(2).max(1);
        let top = self.top();
        let to = match by {
            Move::Up(rows) => top.saturating_sub(rows),
            Move::Down(rows) => top.saturating_add(rows),
            Move::HalfUp => top.saturating_sub(half),
            Move::HalfDown => top.saturating_add(half),
            Move::Top => 0,
            Move::End => self.last_top(),
        };
        let known = self.held.map_or(self.total(), |(_, known)| known);
        self.held = (to < self.last_top()).then_some((to, known));
    }

    /// The line over the prompt while the end is out of sight.
    fn below(&self) -> Option<Line> {
        let (_, known) = self.held?;
        let text = match self.total().saturating_sub(known) {
            0 => "  ↓ ctrl+end goes to the end".to_owned(),
            1 => "  ↓ 1 new row · ctrl+end goes to the end".to_owned(),
            new => format!("  ↓ {new} new rows · ctrl+end goes to the end"),
        };
        Some(Line::new(Tone::Accent, text))
    }

    /// Every row of the screen, first to last. The transcript stands on the
    /// prompt, so a short one leaves the empty rows above it.
    pub fn view(&self, measure: Measure) -> Vec<Shown> {
        let (page, top) = (self.page(), self.top());
        let blank = page.saturating_sub(self.total());
        let mut rows = vec![Shown::default(); blank];
        for index in top..top.saturating_add(page.saturating_sub(blank)) {
            rows.push(Shown {
                line: self.row(index).cloned(),
                picked: self.picked(index, measure),
            });
        }
        if let (Some(line), Some(last)) = (self.below(), rows.last_mut()) {
            *last = Shown {
                line: Some(line),
                picked: None,
            };
        }
        let skip = self.chrome.len().saturating_sub(self.height.max(1));
        rows.extend(self.chrome.iter().skip(skip).map(|line| Shown {
            line: Some(line.clone()),
            picked: None,
        }));
        rows.truncate(self.height.max(1));
        rows
    }

    /// The screen row of the chrome's first row.
    pub fn chrome_top(&self) -> usize {
        self.height.saturating_sub(self.chrome.len())
    }

    /// The transcript row a screen row shows.
    fn at(&self, screen: usize) -> Option<usize> {
        let page = self.page();
        let blank = page.saturating_sub(self.total());
        let index = screen.checked_sub(blank).filter(|_| screen < page)?;
        Some(self.top().saturating_add(index))
    }

    /// A press on the screen starts a selection there. False where there is
    /// no transcript.
    pub fn press(&mut self, (row, cell): (usize, usize), unit: Unit) -> bool {
        self.selection = self.at(row).map(|row| {
            let spot = Spot { row, cell };
            Selection {
                from: spot,
                to: spot,
                unit,
            }
        });
        self.selection.is_some()
    }

    /// The pointer moved with the button down. Past the top or into the
    /// chrome it takes the window along.
    pub fn drag(&mut self, (row, cell): (usize, usize)) {
        if self.selection.is_none() {
            return;
        }
        if row == 0 {
            self.moved(Move::Up(1));
        } else if row >= self.page() {
            self.moved(Move::Down(1));
        }
        let row = row.min(self.page().saturating_sub(1));
        let at = self.at(row).unwrap_or(0);
        if let Some(selection) = self.selection.as_mut() {
            selection.to = Spot { row: at, cell };
        }
    }

    /// Drop the selection. True when there was one.
    pub fn unpick(&mut self) -> bool {
        self.selection.take().is_some()
    }

    /// The cells of transcript row `index` that are selected.
    fn picked(&self, index: usize, measure: Measure) -> Option<Range<usize>> {
        let picked = self.selection?;
        // A press that did not move selects nothing.
        if picked.unit == Unit::Cell && picked.from == picked.to {
            return None;
        }
        let (first, last) = if picked.from <= picked.to {
            (picked.from, picked.to)
        } else {
            (picked.to, picked.from)
        };
        if index < first.row || index > last.row {
            return None;
        }
        let text = &self.row(index)?.text;
        let width = text.chars().map(measure).sum::<usize>();
        let (mut from, mut to) = (0, width);
        if picked.unit != Unit::Line {
            if index == first.row {
                from = first.cell;
            }
            if index == last.row {
                to = last.cell.saturating_add(1);
            }
        }
        if picked.unit == Unit::Word {
            if index == first.row {
                from = word(text, first.cell, measure).start;
            }
            if index == last.row {
                to = word(text, last.cell, measure).end;
            }
        }
        let to = to.min(width);
        (from < to).then_some(from..to)
    }

    /// The selected text, rows joined by line ends, without the spaces that
    /// only fill a row. `None` when nothing is selected.
    pub fn text(&self, measure: Measure) -> Option<String> {
        let picked = self.selection?;
        let first = picked.from.row.min(picked.to.row);
        let last = picked.from.row.max(picked.to.row);
        let rows: Vec<String> = (first..=last)
            .map(
                |index| match (self.row(index), self.picked(index, measure)) {
                    (Some(line), Some(cells)) => {
                        let part = slice(&line.text, &cells, measure);
                        // The margin is the screen's, not the text's.
                        let margin = if cells.start == 0 { "  " } else { "" };
                        part.strip_prefix(margin).unwrap_or(&part).trim_end().into()
                    }
                    _ => String::new(),
                },
            )
            .collect();
        let text = rows.join("\n");
        (!text.trim().is_empty()).then_some(text)
    }
}

/// The full screen as painted.
pub struct Page {
    pub text: Full,
    measure: Measure,
    height: usize,
    /// What each row of the screen shows; empty when nothing is known.
    painted: Vec<Shown>,
    /// How many of the last frame's rows were the open blocks'.
    open: usize,
    /// And how many were fixed.
    fixed: usize,
}

impl Page {
    pub fn new(height: usize, measure: Measure) -> Self {
        Page {
            text: Full::default(),
            measure,
            height,
            painted: Vec::new(),
            open: 0,
            fixed: 0,
        }
    }

    pub fn sized(&mut self, height: usize) {
        self.height = height;
        self.painted.clear();
    }

    /// Something else wrote on the screen: the next frame paints all of it.
    pub fn repaint(&mut self) {
        self.painted.clear();
    }

    /// The transcript is laid out again, or another one begins.
    pub fn forget(&mut self) {
        self.text.clear();
        self.painted.clear();
    }

    pub fn scroll(&mut self, by: Move) {
        self.text.moved(by);
    }

    pub fn picked(&self) -> Option<String> {
        self.text.text(self.measure)
    }

    /// Which row of the frame's live rows a screen row is.
    pub fn region_row(&self, screen: usize) -> Option<usize> {
        let row = screen.checked_sub(self.text.chrome_top())?;
        (row < self.fixed).then(|| self.open.saturating_add(row))
    }

    pub fn region_len(&self) -> usize {
        self.open.saturating_add(self.fixed)
    }

    /// The bytes of one frame: the rows that changed, then the cursor.
    pub fn paint(&mut self, mut frame: Frame, theme: &Theme) -> String {
        self.open = frame.live.len().saturating_sub(frame.fixed);
        self.fixed = frame.fixed;
        let chrome = frame.live.split_off(self.open);
        self.text.set(frame.commit, frame.live, chrome, self.height);
        let view = self.text.view(self.measure);
        let mut out = format!("{BEGIN}{HIDE_CURSOR}");
        for (at, row) in view.iter().enumerate() {
            if self.painted.get(at) == Some(row) {
                continue;
            }
            out.push_str(&format!("\x1b[{};1H", at.saturating_add(1)));
            let Some(line) = &row.line else {
                out.push_str(CLEAR_ROW);
                continue;
            };
            inline::row(&mut out, line, theme);
            if let Some(cells) = &row.picked {
                let text = slice(&line.text, cells, self.measure);
                let text = if theme.ascii {
                    writfold_harness_view::glyph::plain_text(&text).to_string()
                } else {
                    text
                };
                let column = cells.start.saturating_add(1);
                out.push_str(&format!("\x1b[{column}G\x1b[7m{text}\x1b[0m"));
            }
        }
        self.painted = view;
        let cursor = (frame.cursor).and_then(|(row, column)| {
            let row = row.checked_sub(self.open)?;
            Some((self.text.chrome_top().saturating_add(row), column))
        });
        if let Some((row, column)) = cursor {
            let (row, column) = (row.saturating_add(1), column.saturating_add(1));
            out.push_str(&format!("\x1b[{row};{column}H{SHOW_CURSOR}"));
        }
        out.push_str(END);
        out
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

#[cfg(test)]
mod tests;
