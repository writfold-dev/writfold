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
use writfold_harness_view::cells::{Measure, Room};
use writfold_harness_view::line::Line;
use writfold_harness_view::status::{self, Copying};
use writfold_harness_view::sticky;

/// Where the pager is in the transcript.
#[derive(Debug, Default)]
pub struct Pager {
    /// The first row shown. Starts at the end, where the work is.
    top: Option<usize>,
    /// The rows last painted, and what is selected in them.
    pane: Pane,
    /// Where a selection stopped the view from following the end.
    pinned: Option<usize>,
    /// Prompt anchors for the sticky prompt bar in the output pager (#1908).
    anchors: sticky::Anchors,
    /// Full transcript viewport height in rows (excluding status/breadcrumb).
    viewport_page: usize,
}

impl Pager {
    /// Update sticky prompt anchors for the current pager content (#1908).
    pub fn set_anchors(&mut self, anchors: sticky::Anchors) {
        self.anchors = anchors;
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

    /// Row `index` of the pane, and its selected cells reversed.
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
                if let Some(cells) = self.pane.cells(index, measure) {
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
    pub fn screen(
        &mut self,
        (what, rows, copying): (&str, Vec<Line>, Option<&Copying>),
        (room, height): (Room, usize),
        theme: &Theme,
    ) -> String {
        let page = height.saturating_sub(1).max(1);
        self.viewport_page = page;
        let total = rows.len();
        let (top, end, _) = self.window(total, page);
        let layout = self.anchors.resolve(top, page);
        let header = self.anchors.header(layout, room);
        let sticky_rows = if header.is_some() {
            layout.sticky_rows
        } else {
            0
        };
        self.pane.painted(
            rows,
            (sticky_rows, page.saturating_sub(sticky_rows)),
            top.saturating_add(sticky_rows),
        );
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
        let from = top.saturating_add(1).min(end);
        let words = format!("{what} · rows {from}–{end} of {total}");
        let place = [
            words,
            format!("rows {from}–{end} of {total}"),
            format!("{from}–{end} of {total}"),
        ];
        let keys = status::hints(status::Held::Pager);
        let status = status::screen_row((&keys, &[]), &place, copying, room);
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
mod tests {
    use super::*;
    use writfold_harness_view::line::Tone;

    const ROOM: Room = Room {
        draw: writfold_harness_view::cells::Draw::Full,
        width: 100,
        measure: |_| 1,
    };

    fn rows(n: usize) -> Vec<Line> {
        (0..n)
            .map(|i| Line::new(Tone::Plain, format!("row {i}")))
            .collect()
    }

    #[test]
    fn it_opens_at_the_end_and_scrolls_within_the_transcript() {
        let all = rows(50);
        let mut pager = Pager::default();
        assert!(
            pager
                .screen(
                    ("output", all.clone(), None),
                    (ROOM, 11),
                    &Theme::new(crate::theme::Depth::True, false)
                )
                .contains("rows 41–50 of 50")
        );
        pager.moved(Page::Top, 50, 10);
        assert!(
            pager
                .screen(
                    ("output", all.clone(), None),
                    (ROOM, 11),
                    &Theme::new(crate::theme::Depth::True, false)
                )
                .contains("rows 1–10 of 50")
        );
        pager.moved(Page::Up, 50, 10);
        assert!(
            pager
                .screen(
                    ("output", all.clone(), None),
                    (ROOM, 11),
                    &Theme::new(crate::theme::Depth::True, false)
                )
                .contains("rows 1–10")
        );
        pager.moved(Page::Forward, 50, 10);
        assert!(
            pager
                .screen(
                    ("output", all.clone(), None),
                    (ROOM, 11),
                    &Theme::new(crate::theme::Depth::True, false)
                )
                .contains("rows 10–19")
        );
        pager.moved(Page::Bottom, 50, 10);
        pager.moved(Page::Down, 50, 10);
        assert!(
            pager
                .screen(
                    ("output", all.clone(), None),
                    (ROOM, 11),
                    &Theme::new(crate::theme::Depth::True, false)
                )
                .contains("rows 41–50")
        );
    }

    #[test]
    fn a_short_transcript_fits_and_pads() {
        let screen = Pager::default().screen(
            ("output", rows(2), None),
            (ROOM, 6),
            &Theme::new(crate::theme::Depth::True, false),
        );
        assert!(screen.contains("row 0") && screen.contains("rows 1–2 of 2"));
    }

    /// A golden frame of the pager with a selection, at 100 and 60 columns:
    /// the cells reversed, and how the copy went where the row count was. A
    /// view that followed the end stays put until the selection is gone.
    #[test]
    fn a_selection_in_the_pager_is_drawn_and_said_where_the_row_count_was() {
        let theme = Theme::new(crate::theme::Depth::None, false);
        for width in [100, 60] {
            let room = Room { width, ..ROOM };
            let mut pager = Pager::default();
            pager.screen(("output", rows(9), None), (room, 4), &theme);
            assert!(pager.press((0, 4), Unit::Cell));
            pager.drag((1, 4));
            assert_eq!(pager.picked(|_| 1).as_deref(), Some("6\nrow 7"));
            let copying = Copying::Copied(status::Picked::of("6\nrow 7"), "xsel");
            let out = pager.screen(("output", rows(12), Some(&copying)), (room, 4), &theme);
            assert!(
                out.contains("row 6\x1b[0m\x1b[5G\x1b[7m6\x1b[0m"),
                "{out:?}"
            );
            assert!(
                out.contains("row 7\x1b[0m\x1b[1G\x1b[7mrow 7\x1b[0m"),
                "{out:?}"
            );
            // The copy has the place of the row count until a key, as on the
            // status line, and `esc` stays first.
            assert!(out.contains("✓ copied 2 lines"), "{out:?}");
            assert!(out.contains("esc back"), "{out:?}");
            assert!(!out.contains("of 12"), "{out:?}");
            assert!(pager.unpick());
            let out = pager.screen(("output", rows(12), None), (room, 4), &theme);
            assert!(out.contains("rows 10–12 of 12"), "{out:?}");
        }
    }
}
