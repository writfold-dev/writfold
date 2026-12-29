//! Where on the screen the live region is.
use super::Inline;
use std::io::Write;

impl<W: Write> Inline<W> {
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

    /// Which row of the live region a screen row is, if that is known.
    pub fn region_row(&self, screen_row: usize) -> Option<usize> {
        if let Some(full) = &self.full {
            return full.region_row(screen_row);
        }
        let row = screen_row.checked_sub(self.top?)?;
        (row < self.painted.len()).then_some(row)
    }

    /// How many rows the live region has.
    pub fn region_len(&self) -> usize {
        if let Some(full) = &self.full {
            return full.region_len();
        }
        self.painted.len()
    }
}
