//! Where on the screen the live region is.
use super::{HIDE_CURSOR, Inline, SHOW_CURSOR};
use std::io::{self, Write};
use writfold_harness_view::{line::Line, live::Frame};

impl<W: Write> Inline<W> {
    pub(super) fn unchanged(&self, frame: &Frame, next_cursor: Option<(usize, usize)>) -> bool {
        self.had_frame
            && frame.commit.is_empty()
            && frame.live == self.painted
            && frame.fixed == self.fixed
            && next_cursor == self.last_cursor
    }

    pub(super) fn advance_top(&mut self, rows: usize) {
        self.top = self.top.map(|top| top.saturating_add(rows));
        if self.unsure > 0 {
            self.unsure = self.unsure.saturating_sub(rows);
            if self.unsure == 0 {
                // `follow` puts it where the region ends on the last row.
                self.top = Some(self.height);
            }
        }
    }

    pub(super) fn place_cursor(&mut self, out: &mut String, next_cursor: Option<(usize, usize)>) {
        self.had_frame = true;
        self.last_cursor = next_cursor;
        match next_cursor {
            Some((row, column)) => {
                self.seek(out, row);
                out.push_str(&format!(
                    "\r\x1b[{}G{SHOW_CURSOR}",
                    column.saturating_add(1)
                ));
            }
            None => {
                self.seek(out, 0);
                out.push('\r');
                out.push_str(HIDE_CURSOR);
            }
        }
    }

    /// Flush committed scrollback rows without changing the live region (#1794).
    pub fn paint_commit(&mut self, commit: Vec<Line>) -> io::Result<()> {
        if commit.is_empty() || self.full.is_some() {
            return Ok(());
        }
        let frame = Frame {
            commit,
            live: self.painted.clone(),
            fixed: self.fixed,
            cursor: self.last_cursor,
        };
        self.paint(frame)
    }

    /// The region starts on this screen row (the cursor's, asked of the
    /// terminal before the keys are read).
    pub fn starts_at(&mut self, row: usize, height: usize) {
        self.top = Some(row);
        self.height = height;
    }

    /// Set the terminal width in columns so painted rows clip at the edge (#1799).
    pub fn set_width(&mut self, width: usize) {
        self.width = Some(width);
        if let Some(full) = self.full.as_mut() {
            full.set_width(width);
        }
    }

    /// The screen is `height` rows tall now. A region that ended on the
    /// last row still does; otherwise where it starts is no longer known.
    pub fn sized(&mut self, height: usize) {
        if let Some(full) = self.full.as_mut() {
            full.sized(height);
        }
        let at_bottom = self
            .top
            .is_some_and(|top| top.saturating_add(self.painted.len()) >= self.height);
        self.top = self
            .top
            .filter(|_| at_bottom)
            .map(|_| height.saturating_sub(self.painted.len()));
        self.height = height;
    }

    /// A region that does not fit below its top scrolls the screen: it
    /// then ends on the last row.
    pub(super) fn follow(&mut self) {
        let len = self.painted.len();
        let height = self.height;
        if let Some(top) = self
            .top
            .as_mut()
            .filter(|top| top.saturating_add(len) > height)
        {
            *top = height.saturating_sub(len);
        }
    }

    /// Current top screen row of the live region, if known.
    pub fn top(&self) -> Option<usize> {
        self.top
    }

    /// Update the live region's top screen row and length from the writer
    /// thread's word (`Input::Wrote`, #1794).
    pub fn sync_place(&mut self, top: Option<usize>, len: usize) {
        self.top = top;
        self.reported_len = Some(len);
    }

    /// Which row of the live region a screen row is, if that is known.
    pub fn region_row(&self, screen_row: usize) -> Option<usize> {
        if let Some(full) = &self.full {
            return full.region_row(screen_row);
        }
        let row = screen_row.checked_sub(self.top?)?;
        let len = self.reported_len.unwrap_or(self.painted.len());
        (row < len).then_some(row)
    }

    /// How many rows the live region has.
    pub fn region_len(&self) -> usize {
        if let Some(full) = &self.full {
            return full.region_len();
        }
        self.reported_len.unwrap_or(self.painted.len())
    }
}
