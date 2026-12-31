//! Ctrl+O: the whole retained transcript in a pager over the session.
//!
//! The live region folds a call's output to its last rows; the pager
//! shows every row of every block, each agent's included, so nothing the
//! live region folds is lost: a failure, a refusal, an omission or a
//! question is always here in full. It is drawn on the alternate screen,
//! so leaving it gives the inline surface back exactly as it was.
use crate::edge::Page;
use crate::inline::{self, BEGIN, CLEAR_ROW, END};
use crate::select::{Pane, Picking, Unit};
use crate::theme::Theme;
use writfold_harness::id::AgentId;
use writfold_harness_view::cells::{Measure, Room};
use writfold_harness_view::line::Line;
use writfold_harness_view::place::{self, Place, RowMeta};
use writfold_harness_view::scene::Scene;
use writfold_harness_view::status::{self, Copying};
use writfold_harness_view::sticky;

mod search;
pub use search::PagerSearch;

/// Where the pager is in the transcript.
#[derive(Debug, Default)]
pub struct Pager {
    /// The first row shown. Starts at the end, where the work is.
    top: Option<usize>,
    /// Optional initial or resize-preserved scroll [`Place`] (#1798).
    pending_place: Option<Place>,
    /// The rows last painted, and what is selected in them.
    pane: Pane,
    /// Where a selection stopped the view from following the end.
    pinned: Option<usize>,
    /// Prompt anchors for the sticky prompt bar in the output pager (#1908).
    anchors: sticky::Anchors,
    /// Full transcript viewport height in rows (excluding status/breadcrumb).
    viewport_page: usize,
    /// Last painted terminal width (for resize place/selection survival, #1798).
    last_width: usize,
    /// Interactive search state (`/` and `/find`, #1802).
    pub search: PagerSearch,
}

impl Pager {
    /// Open the pager anchored to `place` on its first paint (#1798).
    pub fn open_at(place: Place) -> Self {
        Pager {
            pending_place: Some(place),
            ..Pager::default()
        }
    }

    /// Update sticky prompt anchors for the current pager content (#1908).
    pub fn set_anchors(&mut self, anchors: sticky::Anchors) {
        self.anchors = anchors;
    }

    /// Run a search key or `/find` update against `scene` (or laid `rows`) and
    /// jump the pager viewport to the active match (#1802).
    pub fn handle_search(
        &mut self,
        key: Page,
        scene: Option<&Scene>,
        only: Option<AgentId>,
        rows: &[Line],
        metas: &[RowMeta],
        page: usize,
    ) -> bool {
        match key {
            Page::SearchStart => {
                self.search.start();
                true
            }
            Page::SearchCancel => {
                self.search.cancel();
                true
            }
            Page::SearchChar(c) => {
                self.search.query.push(c);
                self.search.recompute(scene, only, rows);
                self.jump_to_match(rows.len(), metas, page);
                true
            }
            Page::SearchBackspace => {
                self.search.query.pop();
                self.search.recompute(scene, only, rows);
                self.jump_to_match(rows.len(), metas, page);
                true
            }
            Page::SearchEnter => {
                self.search.typing = false;
                if self.search.query.is_empty() {
                    self.search.active = false;
                } else {
                    if self.search.total() == 0 {
                        self.search.recompute(scene, only, rows);
                    }
                    self.jump_to_match(rows.len(), metas, page);
                }
                true
            }
            Page::NextMatch => {
                if self.search.active && !self.search.query.is_empty() {
                    if self.search.total() == 0 {
                        self.search.recompute(scene, only, rows);
                    } else {
                        self.search.step(true);
                    }
                    self.jump_to_match(rows.len(), metas, page);
                }
                true
            }
            Page::PrevMatch => {
                if self.search.active && !self.search.query.is_empty() {
                    if self.search.total() == 0 {
                        self.search.recompute(scene, only, rows);
                    } else {
                        self.search.step(false);
                    }
                    self.jump_to_match(rows.len(), metas, page);
                }
                true
            }
            _ => false,
        }
    }

    /// Initialize search from `/find TEXT` (#1802).
    pub fn start_find(
        &mut self,
        query: String,
        scene: Option<&Scene>,
        only: Option<AgentId>,
        rows: &[Line],
        metas: &[RowMeta],
        page: usize,
    ) {
        self.search.query = query;
        self.search.typing = self.search.query.is_empty();
        self.search.active = true;
        self.search.recompute(scene, only, rows);
        self.jump_to_match(rows.len(), metas, page);
    }

    fn jump_to_match(&mut self, total: usize, metas: &[RowMeta], page: usize) {
        let Some(target) = self.search.current_row(metas) else {
            return;
        };
        let last = total.saturating_sub(page.max(1));
        self.top = Some(target.saturating_sub(2).min(last));
    }

    /// Click on screen row 0 while the sticky bar is shown: jump to the pinned
    /// prompt's start row so it renders unpinned at row 0 (#1908).
    pub fn click_sticky(&mut self, screen_row: usize) -> bool {
        if screen_row != 0 {
            return false;
        }
        let total = self.pane.rows().len();
        let page = self.viewport_page.max(1);
        let (top, _, _) = self.window(total, page);
        let Some(target) = self.anchors.pinned_start(top, page) else {
            return false;
        };
        let last = total.saturating_sub(page);
        self.top = Some(target.min(last));
        self.pinned = None;
        self.pane.unpick();
        true
    }

    /// Follow a key. `total` rows, `page` of them on screen.
    pub fn moved(&mut self, key: Page, total: usize, page: usize) {
        let last = total.saturating_sub(page);
        let top = self.top.unwrap_or(last).min(last);
        let step = page.saturating_sub(1).max(1);
        let next = match key {
            Page::Up => top.saturating_sub(1),
            Page::Down => top.saturating_add(1).min(last),
            Page::Back => top.saturating_sub(step),
            Page::Forward => top.saturating_add(step).min(last),
            Page::Top => 0,
            Page::Bottom | Page::Open | Page::Close => last,
            Page::PrevPrompt => match self.anchors.prev_prompt(top) {
                Some(target) => target.min(last),
                None => return,
            },
            Page::NextPrompt => match self.anchors.next_prompt(top) {
                Some(target) => target.min(last),
                None => return,
            },
            Page::SearchStart
            | Page::SearchChar(_)
            | Page::SearchBackspace
            | Page::SearchEnter
            | Page::SearchCancel
            | Page::NextMatch
            | Page::PrevMatch => return,
        };
        self.top = Some(next);
    }

    /// The first row shown, the end of the rows shown, and whether the
    /// view follows the end of `total` rows with `page` on screen.
    pub fn window(&self, total: usize, page: usize) -> (usize, usize, bool) {
        let last = total.saturating_sub(page);
        let top = self.top.unwrap_or(last).min(last);
        (top, top.saturating_add(page).min(total), top == last)
    }

    /// Row `index` of the pane, and its selected or matched cells reversed.
    fn row(
        &self,
        out: &mut String,
        index: usize,
        width: usize,
        (theme, measure): (&Theme, Measure),
    ) {
        match self.pane.rows().get(index) {
            Some(line) => {
                inline::row(out, line, Some(width), theme);
                let cells = self.pane.cells(index, measure).or_else(|| {
                    self.search
                        .highlight_cells(index, line, self.pane.metas().get(index), measure)
                });
                if let Some(cells) = cells {
                    inline::reverse(out, line, &cells, Some(width), (theme, measure));
                }
            }
            None => out.push_str(CLEAR_ROW),
        }
    }

    /// An opened agent's screen: the breadcrumb, a window of `rows`, then
    /// the chrome (`below`) fixed at the bottom where it was inline.
    pub fn open_screen(
        &mut self,
        (crumb, rows, below): (&Line, Vec<Line>, &[Line]),
        (room, height): (Room, usize),
        theme: &Theme,
    ) -> String {
        let page = height.saturating_sub(below.len()).saturating_sub(1).max(1);
        self.anchors.clear();
        self.viewport_page = page;
        let (top, _, _) = self.window(rows.len(), page);
        self.pane.painted(rows, (1, page), top);
        let mut out = String::from(BEGIN);
        out.push_str("\x1b[H");
        inline::row(&mut out, crumb, Some(room.width), theme);
        out.push_str("\r\n");
        for index in top..top.saturating_add(page) {
            self.row(&mut out, index, room.width, (theme, room.measure));
            out.push_str("\r\n");
        }
        for (at, line) in below.iter().enumerate() {
            inline::row(&mut out, line, Some(room.width), theme);
            if at.saturating_add(1) < below.len() {
                out.push_str("\r\n");
            }
        }
        out.push_str(END);
        out
    }

    /// One screen of `rows` of `height` rows, with a last row that begins
    /// with `what`, or with how a copy went.
    #[cfg(test)]
    pub fn screen(
        &mut self,
        (what, rows, copying): (&str, Vec<Line>, Option<&Copying>),
        (room, height): (Room, usize),
        theme: &Theme,
    ) -> String {
        self.screen_with_meta((what, rows, Vec::new(), copying), (room, height), theme)
    }

    /// [`Pager::screen`] with per-row [`RowMeta`] for resize-surviving scroll &
    /// selection (#1798), search match highlighting (#1802), and paste copy
    /// expansion (#1467).
    pub fn screen_with_meta(
        &mut self,
        (what, rows, metas, copying): (&str, Vec<Line>, Vec<RowMeta>, Option<&Copying>),
        (room, height): (Room, usize),
        theme: &Theme,
    ) -> String {
        let page = height.saturating_sub(1).max(1);
        self.viewport_page = page;
        // Preserve top scroll place and selection across a width change (#1798).
        let mut saved_sel = None;
        if self.last_width != 0 && self.last_width != room.width && !self.pane.metas().is_empty() {
            if let Some(old_top) = self.top
                && let Some(m) = self.pane.metas().get(old_top)
            {
                self.pending_place = Some(Place {
                    block: m.block,
                    part: m.part,
                    offset: m.start,
                });
            }
            saved_sel = self.pane.capture_selection(room.measure);
        }
        self.last_width = room.width;
        if let Some(place) = self.pending_place.take()
            && !metas.is_empty()
            && let Some(row) = place::locate_row_indexed(metas.len(), &|i| metas.get(i), place)
        {
            let last = rows.len().saturating_sub(page);
            self.top = Some(row.min(last));
        }
        let total = rows.len();
        let (top, end, _) = self.window(total, page);
        let layout = self.anchors.resolve(top, page);
        let header = self.anchors.header(layout, room);
        let sticky_rows = if header.is_some() {
            layout.sticky_rows
        } else {
            0
        };
        self.pane.painted_with_meta(
            rows,
            metas,
            (sticky_rows, page.saturating_sub(sticky_rows)),
            top.saturating_add(sticky_rows),
        );
        if let Some(saved) = saved_sel {
            self.pane.restore_selection(saved, room.measure);
        }
        let mut out = String::from(BEGIN);
        out.push_str("\x1b[H");
        if let Some([row0, row1]) = header {
            inline::row(&mut out, &row0, Some(room.width), theme);
            out.push_str("\r\n");
            inline::row(&mut out, &row1, Some(room.width), theme);
            out.push_str("\r\n");
        }
        for index in top.saturating_add(sticky_rows)..top.saturating_add(page) {
            self.row(&mut out, index, room.width, (theme, room.measure));
            out.push_str("\r\n");
        }
        let status = if self.search.active {
            self.search.status_row(room)
        } else {
            let from = top.saturating_add(1).min(end);
            let words = format!("{what} · rows {from}–{end} of {total}");
            let place = [
                words,
                format!("rows {from}–{end} of {total}"),
                format!("{from}–{end} of {total}"),
            ];
            let keys = status::hints(status::Held::Pager);
            status::screen_row((&keys, &[]), &place, copying, room)
        };
        inline::row(&mut out, &status, Some(room.width), theme);
        out.push_str(END);
        out
    }
}

impl Picking for Pager {
    fn press(&mut self, at: (usize, usize), unit: Unit) -> bool {
        let hit = self.pane.press(at, unit);
        // What is selected stays where it is while more arrives.
        if hit && self.top.is_none() {
            let page = self.viewport_page.max(1);
            let top = self.window(self.pane.rows().len(), page).0;
            self.top = Some(top);
            self.pinned = self.top;
        }
        if !hit {
            self.unpick();
        }
        hit
    }

    fn drag(&mut self, at: (usize, usize)) {
        let mut pane = std::mem::take(&mut self.pane);
        let total = pane.rows().len();
        let page = self.viewport_page.max(1);
        pane.drag(at, |up| {
            let key = if up { Page::Up } else { Page::Down };
            self.moved(key, total, page);
            let top = self.window(total, page).0;
            let sticky = self.anchors.resolve(top, page).sticky_rows;
            top.saturating_add(sticky)
        });
        self.pane = pane;
    }

    fn unpick(&mut self) -> bool {
        // A view the selection alone held follows the end again.
        if self.pinned.take().is_some_and(|at| self.top == Some(at)) {
            self.top = None;
        }
        self.pane.unpick()
    }

    fn picked(&self, measure: Measure) -> Option<String> {
        self.pane.text(measure)
    }
}

#[cfg(test)]
mod tests;
