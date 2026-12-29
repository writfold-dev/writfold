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
    moved,
    select::{Picking, Selection, Spot, Unit},
    theme::Theme,
};
use std::ops::Range;
use writfold_harness_view::cells::Measure;
use writfold_harness_view::{
    line::{Line, Tone},
    live::Frame,
};

/// Rows the wheel moves.
pub const WHEEL: usize = 3;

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
        self.selection = self
            .at(row)
            .map(|row| Selection::at(Spot { row, cell }, unit));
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
            selection.reach(Spot { row: at, cell });
        }
    }

    /// Drop the selection. True when there was one.
    pub fn unpick(&mut self) -> bool {
        self.selection.take().is_some()
    }

    /// The cells of transcript row `index` that are selected.
    fn picked(&self, index: usize, measure: Measure) -> Option<Range<usize>> {
        self.selection?.cells(index, self.row(index)?, measure)
    }

    /// The selected text. `None` when nothing is selected.
    pub fn text(&self, measure: Measure) -> Option<String> {
        self.selection?.text(|index| self.row(index), measure)
    }
}

/// The full screen as painted.
pub struct Page {
    pub text: Full,
    measure: Measure,
    height: usize,
    /// Terminal width in columns for clipping painted rows (#1799).
    width: Option<usize>,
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
            width: None,
            painted: Vec::new(),
            open: 0,
            fixed: 0,
        }
    }

    pub fn set_width(&mut self, width: usize) {
        self.width = Some(width);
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
    pub fn paint(&mut self, mut frame: Frame, theme: &Theme, moves: bool) -> String {
        self.open = frame.live.len().saturating_sub(frame.fixed);
        self.fixed = frame.fixed;
        let chrome = frame.live.split_off(self.open);
        self.text.set(frame.commit, frame.live, chrome, self.height);
        let view = self.text.view(self.measure);
        let mut out = format!("{BEGIN}{HIDE_CURSOR}");
        if moves {
            self.shift(&mut out, &view);
        }
        for (at, row) in view.iter().enumerate() {
            if self.painted.get(at) == Some(row) {
                continue;
            }
            out.push_str(&format!("\x1b[{};1H", at.saturating_add(1)));
            let Some(line) = &row.line else {
                out.push_str(CLEAR_ROW);
                continue;
            };
            let plain = |row: &&Shown| moves && row.picked.is_none();
            let was = self.painted.get(at).filter(plain);
            let was = was.and_then(|was| was.line.as_ref());
            if plain(&row) && inline::grown(&mut out, was, line, self.width, theme) {
                continue;
            }
            inline::row(&mut out, line, self.width, theme);
            if let Some(cells) = &row.picked {
                inline::reverse(&mut out, line, cells, self.width, (theme, self.measure));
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

    /// Let the terminal move the transcript's rows that only changed place
    /// (#1807). Nothing is known of the screen when none are painted.
    fn shift(&mut self, out: &mut String, view: &[Shown]) {
        let page = self.text.page();
        if self.painted.len() != view.len() {
            return;
        }
        let (Some(rows), Some(now)) = (self.painted.get_mut(..page), view.get(..page)) else {
            return;
        };
        let weight = |row: &Shown| row.line.as_ref().map_or(0, |line| line.text.len());
        let Some(moved) = moved::between(rows, now, weight) else {
            return;
        };
        moved::apply(rows, moved, &Shown::default());
        out.push_str("\x1b[0m");
        for (row, step) in moved::steps(moved, page) {
            out.push_str(&format!("\x1b[{};1H{step}", row.saturating_add(1)));
        }
    }
}

impl Picking for Page {
    fn press(&mut self, at: (usize, usize), unit: Unit) -> bool {
        self.text.press(at, unit)
    }

    fn drag(&mut self, at: (usize, usize)) {
        self.text.drag(at);
    }

    fn unpick(&mut self) -> bool {
        self.text.unpick()
    }

    fn picked(&self, _: Measure) -> Option<String> {
        self.text.text(self.measure)
    }
}

#[cfg(test)]
mod tests;
