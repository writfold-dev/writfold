//! Full-screen painted page (`Page`, #873, #1800).
use super::{Full, Move, Shown};
use crate::{
    cursor::{HIDE_CURSOR, SHOW_CURSOR},
    inline::{self, BEGIN, CLEAR_ROW, END},
    moved,
    select::{Picking, Unit},
    theme::Theme,
};
use std::sync::Arc;
use writfold_harness_view::cells::{Measure, Room};
use writfold_harness_view::{line::Line, live::Frame, sticky};

/// Visible full-screen frame handed to the writer thread: rows, `(sticky, page)`,
/// and optional screen cursor.
pub type FullView = (Vec<Shown>, (usize, usize), Option<(usize, usize)>);

/// The full screen as painted.
pub struct Page {
    pub text: Full,
    measure: Measure,
    height: usize,
    /// Terminal width in columns for clipping painted rows (#1799).
    width: Option<usize>,
    /// What each row of the screen shows; empty when nothing is known.
    painted: Vec<Shown>,
    /// Whether a frame has been painted since the last clear/resize (#1794).
    had_frame: bool,
    /// Cursor position (screen row, col) painted on the last frame (#1794).
    last_cursor: Option<(usize, usize)>,
    /// How many of the last frame's rows were the open blocks'.
    open: usize,
    /// And how many were fixed.
    fixed: usize,
    /// Sticky header rows (`0` or `2`) on the currently painted frame (#1908).
    last_sticky: usize,
}

impl Page {
    pub fn new(height: usize, measure: Measure) -> Self {
        Page {
            text: Full::default(),
            measure,
            height,
            width: None,
            painted: Vec::new(),
            had_frame: false,
            last_cursor: None,
            open: 0,
            fixed: 0,
            last_sticky: 0,
        }
    }

    pub fn set_width(&mut self, width: usize) {
        self.width = Some(width);
        self.text.set_width(width, self.measure);
    }

    pub fn set_anchors(&mut self, anchors: Arc<sticky::Anchors>, room: Room) {
        self.text.set_anchors(anchors, room);
    }

    pub fn click_sticky(&mut self, screen_row: usize) -> bool {
        self.text.click_sticky(screen_row)
    }

    pub fn sized(&mut self, height: usize) {
        self.height = height;
        self.painted.clear();
        self.had_frame = false;
        self.last_cursor = None;
        self.last_sticky = 0;
    }

    /// Something else wrote on the screen: the next frame paints all of it.
    pub fn repaint(&mut self) {
        self.painted.clear();
        self.had_frame = false;
        self.last_cursor = None;
        self.last_sticky = 0;
    }

    /// The transcript is laid out again, or another one begins.
    pub fn forget(&mut self) {
        self.text.clear();
        self.painted.clear();
        self.had_frame = false;
        self.last_cursor = None;
        self.last_sticky = 0;
    }

    pub fn scroll(&mut self, by: Move) {
        self.text.moved(by);
    }

    pub fn picked_with<'b>(
        &self,
        open_at: &'b dyn Fn(usize) -> Option<&'b Line>,
    ) -> Option<String> {
        self.text.text_with(self.measure, open_at)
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
        self.render_view(frame.cursor, &|_| None, theme, moves)
    }

    /// Paint one full-screen frame reading only visible open rows via
    /// `open_at` (#1800), avoiding cloning the entire open block on every frame.
    pub fn paint_indexed<'b>(
        &mut self,
        frame: Frame,
        open_len: usize,
        open_at: &'b dyn Fn(usize) -> Option<&'b Line>,
        theme: &Theme,
        moves: bool,
    ) -> String {
        self.open = 0;
        self.fixed = frame.fixed;
        self.text
            .set_indexed(frame.commit, open_len, frame.live, self.height);
        self.render_view(frame.cursor, open_at, theme, moves)
    }

    /// Build the visible full-screen view and screen cursor for an indexed
    /// frame without painting it yet (used by the owner thread when handing
    /// the view to the dedicated writer thread, #1794, #1800).
    pub fn view_for<'b>(
        &mut self,
        frame: Frame,
        open_len: usize,
        open_at: &'b dyn Fn(usize) -> Option<&'b Line>,
    ) -> FullView {
        self.open = 0;
        self.fixed = frame.fixed;
        self.text
            .set_indexed(frame.commit, open_len, frame.live, self.height);
        let view = self.text.view_with(self.measure, open_at);
        let cursor = frame.cursor.and_then(|(row, column)| {
            let row = row.checked_sub(self.open)?;
            Some((self.text.chrome_top().saturating_add(row), column))
        });
        (view, (self.text.sticky_rows(), self.text.page()), cursor)
    }

    fn render_view<'b>(
        &mut self,
        cursor: Option<(usize, usize)>,
        open_at: &'b dyn Fn(usize) -> Option<&'b Line>,
        theme: &Theme,
        moves: bool,
    ) -> String {
        let view = self.text.view_with(self.measure, open_at);
        let region = (self.text.sticky_rows(), self.text.page());
        let cursor = cursor.and_then(|(row, column)| {
            let row = row.checked_sub(self.open)?;
            Some((self.text.chrome_top().saturating_add(row), column))
        });
        self.paint_view(view, region, cursor, theme, moves)
    }

    /// Diff `view` and `cursor` against what is currently painted on the
    /// terminal, returning 0 bytes when unchanged (#1794).
    pub fn paint_view(
        &mut self,
        view: Vec<Shown>,
        (sticky, page): (usize, usize),
        cursor: Option<(usize, usize)>,
        theme: &Theme,
        moves: bool,
    ) -> String {
        if self.had_frame && view == self.painted && cursor == self.last_cursor {
            return String::new();
        }
        let mut out = format!("{BEGIN}{HIDE_CURSOR}");
        if moves {
            let shift_top = self.last_sticky.max(sticky);
            self.shift(&mut out, &view, shift_top, page);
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
        self.had_frame = true;
        self.last_cursor = cursor;
        self.last_sticky = sticky;
        if let Some((row, column)) = cursor {
            let (row, column) = (row.saturating_add(1), column.saturating_add(1));
            out.push_str(&format!("\x1b[{row};{column}H{SHOW_CURSOR}"));
        }
        out.push_str(END);
        out
    }

    /// Let the terminal move the transcript's rows that only changed place
    /// (#1807), strictly within `sticky..page` so the pinned header never
    /// flickers (#1908).
    fn shift(&mut self, out: &mut String, view: &[Shown], sticky: usize, page: usize) {
        if self.painted.len() != view.len() || sticky >= page {
            return;
        }
        let (Some(rows), Some(now)) = (self.painted.get_mut(sticky..page), view.get(sticky..page))
        else {
            return;
        };
        let weight = |row: &Shown| row.line.as_ref().map_or(0, |line| line.text.len());
        let Some(moved) = moved::between(rows, now, weight) else {
            return;
        };
        moved::apply(rows, moved, &Shown::default());
        out.push_str("\x1b[0m");
        for (row, step) in moved::steps(moved, page.saturating_sub(sticky)) {
            out.push_str(&format!(
                "\x1b[{};1H{step}",
                sticky.saturating_add(row).saturating_add(1)
            ));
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
