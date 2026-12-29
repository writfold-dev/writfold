//! Full-screen painted page (`Page`, #873, #1800).
use super::{Full, Move, Shown};
use crate::{
    cursor::{HIDE_CURSOR, SHOW_CURSOR},
    inline::{self, BEGIN, CLEAR_ROW, END},
    moved,
    select::{Picking, Unit},
    theme::Theme,
};
use writfold_harness_view::cells::Measure;
use writfold_harness_view::{line::Line, live::Frame};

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

    fn render_view<'b>(
        &mut self,
        cursor: Option<(usize, usize)>,
        open_at: &'b dyn Fn(usize) -> Option<&'b Line>,
        theme: &Theme,
        moves: bool,
    ) -> String {
        let view = self.text.view_with(self.measure, open_at);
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
        let cursor = cursor.and_then(|(row, column)| {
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
