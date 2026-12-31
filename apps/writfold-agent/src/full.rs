//! The full screen (#873): the transcript scrolls in a window over the
//! prompt, which stays on the last rows. [`Full`] is its state and
//! arithmetic and writes nothing: [`Full::view_with`] says what each row of
//! the screen holds. [`Page`] writes the rows that changed.
//!
//! A selection is kept in transcript rows, not screen rows, so it stays on
//! its text while the window moves or more arrives.
use crate::select::{Selection, Spot, Unit};
use std::ops::Range;
use std::sync::Arc;
use writfold_harness_view::cells::{Draw, Measure, Room};
use writfold_harness_view::line::{Line, Tone};
use writfold_harness_view::place::RowMeta;
use writfold_harness_view::sticky;

mod page;
mod place;
pub use page::Page;
pub use place::SavedPlace;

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
    PrevPrompt,
    NextPrompt,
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
    /// Per-row source metadata parallel to `kept` (#1467, #1798).
    kept_meta: Vec<RowMeta>,
    open: Vec<Line>,
    /// Row count of externally cached open blocks when not cloned into `open` (#1800).
    open_len: usize,
    /// The rows fixed at the bottom.
    chrome: Vec<Line>,
    height: usize,
    /// The first row shown once the operator scrolled up, and how many rows
    /// there were then. `None` follows the end.
    held: Option<(usize, usize)>,
    selection: Option<Selection>,
    /// Pending scroll/selection places across a width resize (#1798).
    saved: Option<SavedPlace>,
    /// Prompt anchors and compaction cut for the sticky prompt bar (#1908).
    anchors: Arc<sticky::Anchors>,
    /// Layout room (width/draw) used when rendering the sticky bar (#1908).
    room: Option<Room>,
}

impl Full {
    /// Forget the rows: they are laid out again at another width. Where the
    /// operator was is a row of the old layout, so the end is shown.
    pub fn clear(&mut self) {
        self.kept.clear();
        self.kept_meta.clear();
        self.open.clear();
        self.open_len = 0;
        self.held = None;
        self.selection = None;
        self.saved = None;
        self.anchors = Arc::default();
    }

    /// Update sticky prompt anchors and layout room (#1908).
    pub fn set_anchors(&mut self, anchors: Arc<sticky::Anchors>, room: Room) {
        self.anchors = anchors;
        self.room = Some(room);
    }

    /// Update terminal width when no full `Room` has been supplied yet.
    pub(super) fn set_width(&mut self, width: usize, measure: Measure) {
        self.room = Some(match self.room {
            Some(room) => Room { width, ..room },
            None => Room {
                width,
                measure,
                draw: Draw::Full,
            },
        });
    }

    /// Current sticky header layout decision from the proved kernel (#1908).
    pub(super) fn sticky_layout(&self) -> sticky::Layout {
        self.anchors.resolve(self.top(), self.page())
    }

    /// Screen rows currently occupied by the sticky bar (`0` or `2`).
    pub(super) fn sticky_rows(&self) -> usize {
        if self.room.is_none() {
            return 0;
        }
        self.sticky_layout().sticky_rows
    }

    /// Click on screen row 0 while the sticky bar is visible: jump to the
    /// pinned prompt's start row so it renders unpinned at row 0 (#1908).
    /// Clicking row 1 (hairline rule) is a no-op.
    pub fn click_sticky(&mut self, screen_row: usize) -> bool {
        if screen_row != 0 || self.room.is_none() {
            return false;
        }
        let Some(target) = self.anchors.pinned_start(self.top(), self.page()) else {
            return false;
        };
        let to = target.min(self.last_top());
        let known = self.held.map_or(self.total(), |(_, known)| known);
        self.held = (to < self.last_top()).then_some((to, known));
        self.selection = None;
        true
    }

    /// The next frame's rows.
    pub fn set(&mut self, commit: Vec<Line>, open: Vec<Line>, chrome: Vec<Line>, height: usize) {
        self.kept.extend(commit);
        self.open_len = open.len();
        self.open = open;
        self.chrome = chrome;
        self.height = height;
    }

    /// [`Full::set_indexed`] together with per-row [`RowMeta`] for committed rows (#1798).
    pub fn set_indexed_with_meta(
        &mut self,
        commit: Vec<Line>,
        commit_meta: Vec<RowMeta>,
        open_len: usize,
        chrome: Vec<Line>,
        height: usize,
    ) {
        let len = commit.len();
        self.kept.extend(commit);
        if commit_meta.len() == len {
            self.kept_meta.extend(commit_meta);
        } else {
            self.kept_meta.resize(self.kept.len(), RowMeta::default());
        }
        self.open.clear();
        self.open_len = open_len;
        self.chrome = chrome;
        self.height = height;
    }

    fn total(&self) -> usize {
        self.kept
            .len()
            .saturating_add(self.open_len.max(self.open.len()))
    }

    fn row<'a, 'b: 'a>(
        &'a self,
        index: usize,
        open_at: &'b dyn Fn(usize) -> Option<&'b Line>,
    ) -> Option<&'a Line> {
        match index.checked_sub(self.kept.len()) {
            None => self.kept.get(index),
            Some(open) if !self.open.is_empty() => self.open.get(open),
            Some(open) => open_at(open),
        }
    }

    /// Rows for the transcript: what the chrome leaves, one at least.
    pub(super) fn page(&self) -> usize {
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
            Move::PrevPrompt => match self.anchors.prev_prompt(top) {
                Some(target) => target,
                None => return,
            },
            Move::NextPrompt => match self.anchors.next_prompt(top) {
                Some(target) => target.min(self.last_top()),
                None => return,
            },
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

    /// Every row of the screen, first to last.
    #[cfg(test)]
    pub fn view(&self, measure: Measure) -> Vec<Shown> {
        self.view_with(measure, &|_| None)
    }

    /// Every row of the screen, backed by zero-clone indexed lookup for open blocks (#1800).
    #[cfg(test)]
    pub fn view_with<'b>(
        &self,
        measure: Measure,
        open_at: &'b dyn Fn(usize) -> Option<&'b Line>,
    ) -> Vec<Shown> {
        self.view_with_meta(measure, open_at, &|_| None)
    }

    /// [`Full::view_with`] also supplying open-block [`RowMeta`] for paste-word
    /// double-click highlighting (#1467).
    pub fn view_with_meta<'b>(
        &self,
        measure: Measure,
        open_at: &'b dyn Fn(usize) -> Option<&'b Line>,
        open_meta: &'b dyn Fn(usize) -> Option<&'b RowMeta>,
    ) -> Vec<Shown> {
        let (page, top) = (self.page(), self.top());
        let blank = page.saturating_sub(self.total());
        let layout = self.sticky_layout();
        let header = self
            .room
            .map(|room| Room { measure, ..room })
            .and_then(|room| self.anchors.header(layout, room));
        let sticky_rows = if header.is_some() {
            layout.sticky_rows
        } else {
            0
        };
        let mut rows = Vec::with_capacity(self.height.max(1));
        if let Some([row0, row1]) = header {
            rows.push(Shown {
                line: Some(row0),
                picked: None,
            });
            rows.push(Shown {
                line: Some(row1),
                picked: None,
            });
        }
        rows.resize(rows.len().saturating_add(blank), Shown::default());
        let body_start = top.saturating_add(sticky_rows);
        let body_end = top.saturating_add(page.saturating_sub(blank));
        for index in body_start..body_end {
            rows.push(Shown {
                line: self.row(index, open_at).cloned(),
                picked: self.picked(index, measure, open_at, open_meta),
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

    /// The transcript row a screen row shows. Sticky header rows (`0..sticky_rows`)
    /// are non-selectable chrome and return `None` (#1908).
    fn at(&self, screen: usize) -> Option<usize> {
        let page = self.page();
        if screen < self.sticky_rows() {
            return None;
        }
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

    /// The pointer moved with the button down. Past the top (or into the sticky
    /// header) or into the chrome it takes the window along.
    pub fn drag(&mut self, (row, cell): (usize, usize)) {
        if self.selection.is_none() {
            return;
        }
        if row <= self.sticky_rows() {
            self.moved(Move::Up(1));
        } else if row >= self.page() {
            self.moved(Move::Down(1));
        }
        let row = row
            .max(self.sticky_rows())
            .min(self.page().saturating_sub(1));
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
    fn picked<'b>(
        &self,
        index: usize,
        measure: Measure,
        open_at: &'b dyn Fn(usize) -> Option<&'b Line>,
        open_meta: &'b dyn Fn(usize) -> Option<&'b RowMeta>,
    ) -> Option<Range<usize>> {
        self.selection?.cells_with_meta(
            index,
            self.row(index, open_at)?,
            self.meta(index, open_meta),
            measure,
        )
    }

    /// The selected text. `None` when nothing is selected.
    pub fn text(&self, measure: Measure) -> Option<String> {
        self.text_with_meta(measure, &|_| None, &|_| None)
    }

    /// Selected text, supplying open-block [`RowMeta`] so selected
    /// paste words expand back to their exact bytes (#1467).
    pub fn text_with_meta<'b>(
        &self,
        measure: Measure,
        open_at: &'b dyn Fn(usize) -> Option<&'b Line>,
        open_meta: &'b dyn Fn(usize) -> Option<&'b RowMeta>,
    ) -> Option<String> {
        self.selection?.text_with_meta(
            |index| self.row(index, open_at),
            |index| self.meta(index, open_meta),
            measure,
        )
    }
}

#[cfg(test)]
use crate::theme::Theme;
#[cfg(test)]
use writfold_harness_view::live::Frame;

#[cfg(test)]
mod sticky_tests;
#[cfg(test)]
mod tests;
