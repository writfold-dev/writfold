//! What the mouse selects (#873, #953): from a press to where the pointer
//! is, in rows of whatever is shown, and the text a copy of it takes. A copy
//! holds the text and not the chrome: the layout says of each row which
//! bytes are its own and how the row joins the one above.
use std::ops::Range;
use writfold_harness_view::cells::{Measure, cells};
use writfold_harness_view::{
    line::{Join, Line},
    place::{self, Place, RowMeta},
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

    /// The unit of this selection (`Cell`, `Word`, `Line`).
    pub fn unit(&self) -> Unit {
        self.unit
    }

    /// The ordered `(start, end)` spots of this selection.
    pub fn span(&self) -> (Spot, Spot) {
        self.ends()
    }

    /// Rebuild a selection from explicit `(from, to, unit)` spots (after resize, #1798).
    pub fn from_spots(from: Spot, to: Spot, unit: Unit) -> Self {
        Selection { from, to, unit }
    }

    /// The cells of row `index` that are selected: none of the layout's own.
    #[cfg(test)]
    pub fn cells(&self, index: usize, line: &Line, measure: Measure) -> Option<Range<usize>> {
        self.cells_with_meta(index, line, None, measure)
    }

    /// [`Selection::cells`] aware of paste-word boundaries (double-click selects
    /// the whole paste word, #1467) and whole-glyph snapping (#1798).
    pub fn cells_with_meta(
        &self,
        index: usize,
        line: &Line,
        meta: Option<&RowMeta>,
        measure: Measure,
    ) -> Option<Range<usize>> {
        // A press that did not move selects nothing.
        if self.unit == Unit::Cell && self.from == self.to {
            return None;
        }
        let (first, last) = self.ends();
        if index < first.row || index > last.row || line.joins == Join::Added {
            return None;
        }
        let text = &line.text;
        let width = cells(text, measure);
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
                from = word_or_paste(text, first.cell, meta, measure).start;
            }
            if index == last.row {
                to = word_or_paste(text, last.cell, meta, measure).end;
            }
        }
        let chrome = text.get(..line.chrome).unwrap_or(text);
        let from = from.max(cells(chrome, measure));
        let to = to.min(width);
        let (from, to) = snap_glyph_borders(text, from, to, measure);
        (from < to).then_some(from..to)
    }

    /// The selected text, `row` giving each row: the layout's line ends are
    /// undone and its chrome left out. `None` when nothing is selected.
    #[cfg(test)]
    pub fn text<'a>(
        &self,
        row: impl Fn(usize) -> Option<&'a Line>,
        measure: Measure,
    ) -> Option<String> {
        self.text_with_meta(row, |_| None, measure)
    }

    /// [`Selection::text`] expanding any selected paste words back to their
    /// exact raw paste bytes (#1467).
    pub fn text_with_meta<'a>(
        &self,
        row: impl Fn(usize) -> Option<&'a Line>,
        meta: impl Fn(usize) -> Option<&'a RowMeta>,
        measure: Measure,
    ) -> Option<String> {
        let (first, last) = self.ends();
        let mut out: Option<String> = None;
        for index in first.row..=last.row {
            let Some(line) = row(index).filter(|line| line.joins != Join::Added) else {
                continue;
            };
            let row_meta = meta(index);
            let cells_range = self.cells_with_meta(index, line, row_meta, measure);
            // An end that reaches only a gutter takes no line of its own.
            let drawn = line.chrome > 0 && cells_range.is_none();
            if drawn && (index == first.row || index == last.row) {
                continue;
            }
            let part = match cells_range {
                None => String::new(),
                Some(ref range) => {
                    if let Some(m) = row_meta.filter(|m| !m.expands.is_empty()) {
                        slice_expanded(&line.text, range, &m.expands, measure)
                    } else {
                        slice(&line.text, range, measure)
                    }
                }
            };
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

/// Snap `(from, to)` outward to whole glyph boundaries so wide glyphs (2 cells)
/// are never half-selected or half-redrawn (#1798).
fn snap_glyph_borders(text: &str, from: usize, to: usize, measure: Measure) -> (usize, usize) {
    if from >= to {
        return (from, to);
    }
    let (mut snapped_from, mut snapped_to) = (from, to);
    let mut at = 0_usize;
    for ch in text.chars() {
        let end = at.saturating_add(measure(ch));
        if at < from && from < end {
            snapped_from = at;
        }
        if at < to && to < end {
            snapped_to = end;
        }
        at = end;
    }
    (snapped_from, snapped_to)
}

/// Like [`word`], but if `cell` falls inside a paste word in `meta.expands`,
/// selects the entire paste word (#1467).
fn word_or_paste(
    text: &str,
    cell: usize,
    meta: Option<&RowMeta>,
    measure: Measure,
) -> Range<usize> {
    if let Some(m) = meta {
        for &(lo, hi, _) in &m.expands {
            let start = cells(text.get(..lo).unwrap_or_default(), measure);
            let end = start.saturating_add(cells(text.get(lo..hi).unwrap_or_default(), measure));
            if start <= cell && cell < end {
                return start..end;
            }
        }
    }
    word(text, cell, measure)
}

/// Slice `text` across `cells_range`, replacing any overlapped paste-word
/// ranges in `expands` with their exact raw paste bytes (#1467).
fn slice_expanded(
    text: &str,
    cells_range: &Range<usize>,
    expands: &[(usize, usize, String)],
    measure: Measure,
) -> String {
    let mut out = String::new();
    let mut at_cell = 0_usize;
    let mut pos = 0_usize;
    for &(lo, hi, ref raw) in expands {
        if lo < pos || hi > text.len() {
            continue;
        }
        let before = text.get(pos..lo).unwrap_or_default();
        let before_w = cells(before, measure);
        if at_cell < cells_range.end && at_cell.saturating_add(before_w) > cells_range.start {
            let sub = cells_range.start.saturating_sub(at_cell)
                ..cells_range.end.saturating_sub(at_cell).min(before_w);
            out.push_str(&slice(before, &sub, measure));
        }
        at_cell = at_cell.saturating_add(before_w);
        let word_str = text.get(lo..hi).unwrap_or_default();
        let word_w = cells(word_str, measure);
        let word_end = at_cell.saturating_add(word_w);
        if at_cell < cells_range.end && word_end > cells_range.start {
            out.push_str(raw);
        }
        at_cell = word_end;
        pos = hi;
    }
    let tail = text.get(pos..).unwrap_or_default();
    let tail_w = cells(tail, measure);
    if at_cell < cells_range.end && at_cell.saturating_add(tail_w) > cells_range.start {
        let sub = cells_range.start.saturating_sub(at_cell)
            ..cells_range.end.saturating_sub(at_cell).min(tail_w);
        out.push_str(&slice(tail, &sub, measure));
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
    /// Per-row source metadata beside `rows` (#1467, #1798).
    metas: Vec<RowMeta>,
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
        self.metas.clear();
        (self.rows, self.at, self.page, self.top) = (rows, at, page, top);
    }

    /// What was just painted, together with per-row [`RowMeta`] (#1467, #1798).
    pub fn painted_with_meta(
        &mut self,
        rows: Vec<Line>,
        metas: Vec<RowMeta>,
        (at, page): (usize, usize),
        top: usize,
    ) {
        (self.rows, self.metas, self.at, self.page, self.top) = (rows, metas, at, page, top);
    }

    pub fn metas(&self) -> &[RowMeta] {
        &self.metas
    }

    /// Capture the current selection as `(from_place, to_place, unit)` before a resize (#1798).
    pub fn capture_selection(&self, measure: Measure) -> Option<(Place, Place, Unit)> {
        let sel = self.picked?;
        let (first, last) = sel.span();
        let from_line = self.rows.get(first.row)?;
        let from_meta = self.metas.get(first.row)?;
        let to_line = self.rows.get(last.row)?;
        let to_meta = self.metas.get(last.row)?;
        Some((
            place::row_to_place(from_line, from_meta, first.cell, measure),
            place::row_to_place(to_line, to_meta, last.cell, measure),
            sel.unit(),
        ))
    }

    /// Restore a captured selection after re-laying rows at a new width (#1798).
    pub fn restore_selection(&mut self, (from, to, unit): (Place, Place, Unit), measure: Measure) {
        let f = place::place_to_spot_indexed(
            self.rows.len(),
            &|i| self.rows.get(i),
            &|i| self.metas.get(i),
            from,
            measure,
        );
        let t = place::place_to_spot_indexed(
            self.rows.len(),
            &|i| self.rows.get(i),
            &|i| self.metas.get(i),
            to,
            measure,
        );
        if let (Some((fr, fc)), Some((tr, tc))) = (f, t) {
            self.picked = Some(Selection::from_spots(
                Spot { row: fr, cell: fc },
                Spot { row: tr, cell: tc },
                unit,
            ));
        } else {
            self.picked = None;
        }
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
        self.picked?
            .cells_with_meta(index, line, self.metas.get(index), measure)
    }

    pub fn text(&self, measure: Measure) -> Option<String> {
        self.picked?.text_with_meta(
            |index| self.rows.get(index),
            |index| self.metas.get(index),
            measure,
        )
    }
}

#[cfg(test)]
mod tests;
