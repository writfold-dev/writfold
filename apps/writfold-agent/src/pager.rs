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
use writfold_harness::id::AgentId;
use writfold_harness_view::{
    layout::{self, Room},
    line::{Line, Tone},
    scene::Scene,
};

/// Where the pager is in the transcript.
#[derive(Debug, Default)]
pub struct Pager {
    /// The first row shown. Starts at the end, where the work is.
    top: Option<usize>,
    /// The status line's text when one agent's transcript is open.
    pub title: Option<String>,
}

/// Every row of the transcript, a child's rows marked with its name; or,
/// with `only`, every row of that one agent's, unmarked.
pub fn transcript(scene: &Scene, room: Room, only: Option<AgentId>) -> Vec<Line> {
    let mut out = Vec::new();
    for block in &scene.blocks {
        if only.is_some_and(|agent| agent != block.agent) {
            continue;
        }
        if block.agent == AgentId::MAIN || only.is_some() {
            out.extend(layout::expanded(block, room));
            continue;
        }
        let name = (scene.agents.iter())
            .find(|row| row.agent == block.agent)
            .map_or("agent", |row| row.name.as_str());
        let mark = format!("{name} │ ");
        let narrower = Room {
            width: room
                .width
                .saturating_sub(mark.chars().map(room.measure).sum()),
            measure: room.measure,
        };
        out.extend((layout::expanded(block, narrower).into_iter()).map(|line| {
            let mut marked = Line::new(Tone::Faint, mark.as_str()).filled(line.fill);
            for (tone, text) in line.runs() {
                marked.push(tone, text);
            }
            marked
        }));
    }
    out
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

    /// One screen of `rows` with a status line, `height` rows in all.
    pub fn screen(&self, rows: &[Line], height: usize, theme: &Theme) -> String {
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
        let status = Line::new(
            Tone::Dim,
            match &self.title {
                Some(title) => format!("{title} · rows {from}–{end} of {}", rows.len()),
                None => format!(
                    "output · rows {from}–{end} of {} · ↑↓ j k · PgUp PgDn · g G · esc, q or ctrl+o closes",
                    rows.len()
                ),
            },
        );
        inline::row(&mut out, &status, theme);
        out.push_str(END);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                .screen(&all, 11, &Theme::new(crate::theme::Depth::True, false))
                .contains("rows 41–50 of 50")
        );
        pager.moved(Page::Top, 50, 10);
        assert!(
            pager
                .screen(&all, 11, &Theme::new(crate::theme::Depth::True, false))
                .contains("rows 1–10 of 50")
        );
        pager.moved(Page::Up, 50, 10);
        assert!(
            pager
                .screen(&all, 11, &Theme::new(crate::theme::Depth::True, false))
                .contains("rows 1–10")
        );
        pager.moved(Page::Forward, 50, 10);
        assert!(
            pager
                .screen(&all, 11, &Theme::new(crate::theme::Depth::True, false))
                .contains("rows 10–19")
        );
        pager.moved(Page::Bottom, 50, 10);
        pager.moved(Page::Down, 50, 10);
        assert!(
            pager
                .screen(&all, 11, &Theme::new(crate::theme::Depth::True, false))
                .contains("rows 41–50")
        );
    }

    #[test]
    fn a_short_transcript_fits_and_pads() {
        let screen =
            Pager::default().screen(&rows(2), 6, &Theme::new(crate::theme::Depth::True, false));
        assert!(screen.contains("row 0") && screen.contains("rows 1–2 of 2"));
    }
}
