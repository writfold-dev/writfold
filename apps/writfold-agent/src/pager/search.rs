//! Interactive search state and status-row rendering for the pager (#1802,
//! RFC `2026-12-27-reading-a-long-session`).
use std::ops::Range;
use writfold_harness::id::AgentId;
use writfold_harness_view::cells::{Measure, Room, cells, fit_line};
use writfold_harness_view::line::{Line, Tone};
use writfold_harness_view::place::{self, RowMeta};
use writfold_harness_view::scene::Scene;
use writfold_harness_view::search::{self, Match};

/// Interactive search state held inside [`super::Pager`].
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PagerSearch {
    pub query: String,
    /// True while the operator is actively typing after `/`.
    pub typing: bool,
    /// True when the search bar / match count should be displayed.
    pub active: bool,
    /// Block-level matches when searching a transcript (`Scene`).
    pub matches: Vec<Match>,
    /// Line-level fallback matches when searching `/help` or a text sheet.
    pub line_matches: Vec<(usize, usize, usize)>,
    /// Index of the currently focused match in `matches` or `line_matches`.
    pub current: Option<usize>,
}

impl PagerSearch {
    pub fn start(&mut self) {
        self.query.clear();
        self.typing = true;
        self.active = true;
        self.matches.clear();
        self.line_matches.clear();
        self.current = None;
    }

    pub fn cancel(&mut self) {
        self.typing = false;
        self.active = false;
        self.query.clear();
        self.matches.clear();
        self.line_matches.clear();
        self.current = None;
    }

    pub fn total(&self) -> usize {
        if !self.matches.is_empty() {
            self.matches.len()
        } else {
            self.line_matches.len()
        }
    }

    /// Recompute matches for `self.query` over `scene` (if transcript) or
    /// `rows` (fallback for help/sheets), selecting the first match.
    pub fn recompute(&mut self, scene: Option<&Scene>, only: Option<AgentId>, rows: &[Line]) {
        self.matches.clear();
        self.line_matches.clear();
        if self.query.is_empty() {
            self.current = None;
            return;
        }
        if let Some(scene) = scene {
            self.matches = search::find_in_scene(scene, &self.query, only);
            self.current = (!self.matches.is_empty()).then_some(0);
        } else {
            self.line_matches = search::find_in_lines(rows, &self.query);
            self.current = (!self.line_matches.is_empty()).then_some(0);
        }
    }

    /// Move to the next (`forward == true`) or previous (`forward == false`)
    /// match, wrapping around.
    pub fn step(&mut self, forward: bool) {
        let total = self.total();
        if total == 0 {
            self.current = None;
            return;
        }
        self.current = Some(match self.current {
            None => 0,
            Some(cur) if forward => cur.saturating_add(1) % total,
            Some(0) => total.saturating_sub(1),
            Some(cur) => cur.saturating_sub(1),
        });
    }

    /// Resolve the row index of the currently focused match in `metas` / `rows`.
    pub fn current_row(&self, metas: &[RowMeta]) -> Option<usize> {
        let cur = self.current?;
        if let Some(&m) = self.matches.get(cur) {
            return place::locate_row_indexed(metas.len(), &|i| metas.get(i), m.place);
        }
        self.line_matches.get(cur).map(|&(row, _, _)| row)
    }

    /// Highlight cell range for the currently focused match on `row_idx`.
    pub fn highlight_cells(
        &self,
        row_idx: usize,
        line: &Line,
        meta: Option<&RowMeta>,
        measure: Measure,
    ) -> Option<Range<usize>> {
        let cur = self.current?;
        if let (Some(&m), Some(meta)) = (self.matches.get(cur), meta) {
            return search::match_cells_on_row(line, meta, m, measure);
        }
        let &(r, byte_start, byte_len) = self.line_matches.get(cur)?;
        if r != row_idx {
            return None;
        }
        let before = line.text.get(..byte_start).unwrap_or_default();
        let matched = line
            .text
            .get(byte_start..byte_start.saturating_add(byte_len))
            .unwrap_or_default();
        let start = cells(before, measure);
        let end = start.saturating_add(cells(matched, measure));
        (start < end).then_some(start..end)
    }

    /// Render the pager's last row while search is active (matching the 80 and
    /// 120 column sketches in RFC `2026-12-27-reading-a-long-session`).
    pub fn status_row(&self, room: Room) -> Line {
        let left = format!("/{}", self.query);
        let total = self.total();
        let right_forms: Vec<String> = if self.query.is_empty() {
            vec![
                "type to search · enter keep · esc".to_owned(),
                "esc".to_owned(),
            ]
        } else if total == 0 {
            vec!["not found · esc".to_owned(), "not found".to_owned()]
        } else {
            let cur = self.current.unwrap_or(0).saturating_add(1);
            vec![
                format!("{cur} of {total} · n next · N back · enter keep · esc"),
                format!("{cur} of {total} · n next · esc"),
                format!("{cur} of {total} · esc"),
                format!("{cur}/{total}"),
            ]
        };
        let left_w = cells(&left, room.measure);
        let right = right_forms
            .iter()
            .find(|r| {
                left_w
                    .saturating_add(2)
                    .saturating_add(cells(r, room.measure))
                    <= room.width
            })
            .or_else(|| right_forms.last())
            .map_or("", String::as_str);
        let right_w = cells(right, room.measure);
        let avail_left = room.width.saturating_sub(right_w.saturating_add(2));
        let shown_left = if left_w > avail_left {
            writfold_harness_view::cells::fit(
                &left,
                Room {
                    width: avail_left,
                    ..room
                },
            )
        } else {
            left
        };
        let gap = room
            .width
            .saturating_sub(cells(&shown_left, room.measure))
            .saturating_sub(right_w);
        let mut line = Line::new(Tone::Plain, shown_left);
        if gap > 0 {
            line.push(Tone::Plain, &" ".repeat(gap));
        }
        line.push(Tone::Dim, right);
        fit_line(line, room)
    }
}
