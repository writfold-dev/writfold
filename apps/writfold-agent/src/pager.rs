//! Ctrl+O: the whole retained transcript in a pager over the session.
//!
//! The live region folds a call's output to its last rows; the pager
//! shows every row of every block, each agent's included, so nothing the
//! live region folds is lost: a failure, a refusal, an omission or a
//! question is always here in full. It is drawn on the alternate screen,
//! so leaving it gives the inline surface back exactly as it was.
use crate::edge::Page;
use crate::inline::{self, BEGIN, CLEAR_ROW, END};
use crate::terminal::{self, ENTER_OVERLAY, LEAVE_OVERLAY};
use crate::theme::Theme;
use writfold_harness_view::line::Line;
use writfold_harness_view::{layout::Room, status};

/// Where the pager is in the transcript.
#[derive(Debug, Default)]
pub struct Pager {
    /// The first row shown. Starts at the end, where the work is.
    top: Option<usize>,
}

impl Pager {
    /// Open the overlay; it starts at the end.
    pub fn open() -> (Self, &'static str) {
        terminal::overlay(true);
        (Pager::default(), ENTER_OVERLAY)
    }

    /// Close the overlay.
    pub fn close() -> &'static str {
        terminal::overlay(false);
        LEAVE_OVERLAY
    }

    /// Follow a key. `total` rows, `page` of them on screen.
    pub fn moved(&mut self, key: Page, total: usize, page: usize) {
        let last = total.saturating_sub(page);
        let top = self.top.unwrap_or(last).min(last);
        let step = page.saturating_sub(1).max(1);
        self.top = Some(match key {
            Page::Up => top.saturating_sub(1),
            Page::Down => top.saturating_add(1).min(last),
            Page::Back => top.saturating_sub(step),
            Page::Forward => top.saturating_add(step).min(last),
            Page::Top => 0,
            Page::Bottom | Page::Open | Page::Close => last,
        });
    }

    /// The first row shown, the end of the rows shown, and whether the
    /// view follows the end of `total` rows with `page` on screen.
    pub fn window(&self, total: usize, page: usize) -> (usize, usize, bool) {
        let last = total.saturating_sub(page);
        let top = self.top.unwrap_or(last).min(last);
        (top, top.saturating_add(page).min(total), top == last)
    }

    /// An opened agent's screen: the breadcrumb, a window of `rows`, then
    /// the chrome (`below`) fixed at the bottom where it was inline.
    pub fn open_screen(
        &self,
        crumb: &Line,
        rows: &[Line],
        below: &[Line],
        height: usize,
        theme: &Theme,
    ) -> String {
        let page = height.saturating_sub(below.len()).saturating_sub(1).max(1);
        let (top, _, _) = self.window(rows.len(), page);
        let mut out = String::from(BEGIN);
        out.push_str("\x1b[H");
        inline::row(&mut out, crumb, theme);
        out.push_str("\r\n");
        for index in top..top.saturating_add(page) {
            match rows.get(index) {
                Some(line) => inline::row(&mut out, line, theme),
                None => out.push_str(CLEAR_ROW),
            }
            out.push_str("\r\n");
        }
        for (at, line) in below.iter().enumerate() {
            inline::row(&mut out, line, theme);
            if at.saturating_add(1) < below.len() {
                out.push_str("\r\n");
            }
        }
        out.push_str(END);
        out
    }

    /// One screen of `rows` of `height` rows, with a last row that begins with `what`.
    pub fn screen(
        &self,
        (what, rows): (&str, &[Line]),
        (room, height): (Room, usize),
        theme: &Theme,
    ) -> String {
        let page = height.saturating_sub(1).max(1);
        let last = rows.len().saturating_sub(page);
        let top = self.top.unwrap_or(last).min(last);
        let mut out = String::from(BEGIN);
        out.push_str("\x1b[H");
        for index in top..top.saturating_add(page) {
            match rows.get(index) {
                Some(line) => inline::row(&mut out, line, theme),
                None => out.push_str(CLEAR_ROW),
            }
            out.push_str("\r\n");
        }
        let end = top.saturating_add(page).min(rows.len());
        let from = top.saturating_add(1).min(end);
        let words = format!("{what} · rows {from}–{end} of {}", rows.len());
        let status = status::paged(&words, room);
        inline::row(&mut out, &status, theme);
        out.push_str(END);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use writfold_harness_view::line::Tone;

    const ROOM: Room = Room {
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
                    ("output", &all),
                    (ROOM, 11),
                    &Theme::new(crate::theme::Depth::True, false)
                )
                .contains("rows 41–50 of 50")
        );
        pager.moved(Page::Top, 50, 10);
        assert!(
            pager
                .screen(
                    ("output", &all),
                    (ROOM, 11),
                    &Theme::new(crate::theme::Depth::True, false)
                )
                .contains("rows 1–10 of 50")
        );
        pager.moved(Page::Up, 50, 10);
        assert!(
            pager
                .screen(
                    ("output", &all),
                    (ROOM, 11),
                    &Theme::new(crate::theme::Depth::True, false)
                )
                .contains("rows 1–10")
        );
        pager.moved(Page::Forward, 50, 10);
        assert!(
            pager
                .screen(
                    ("output", &all),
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
                    ("output", &all),
                    (ROOM, 11),
                    &Theme::new(crate::theme::Depth::True, false)
                )
                .contains("rows 41–50")
        );
    }

    #[test]
    fn a_short_transcript_fits_and_pads() {
        let screen = Pager::default().screen(
            ("output", &rows(2)),
            (ROOM, 6),
            &Theme::new(crate::theme::Depth::True, false),
        );
        assert!(screen.contains("row 0") && screen.contains("rows 1–2 of 2"));
    }
}
