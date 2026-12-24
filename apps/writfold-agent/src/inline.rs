//! An inline terminal surface: append to the scrollback, repaint a small
//! live region below it.
//!
//! Between frames the cursor rests on the frame's cursor (the prompt) or,
//! with none, on the first row of the live region.
//! One frame is one buffered write inside a synchronized update (DEC mode
//! 2026), so a terminal that supports it never shows a half-drawn frame and
//! one that does not ignores the two markers. [`Inline`] writes to any
//! `Write`, so a load test can measure it without a terminal;
//! [`crate::terminal::Terminal`] owns the terminal's mode. The Ctrl+O
//! pager is the one overlay drawn on the alternate screen
//! ([`crate::pager`]); leaving it brings this surface back as it was.
use crate::theme::{Depth, Theme};
use std::io::{self, Write};
use writfold_harness_view::{
    damage::{self, Patch},
    line::{Line, Tone},
    live::Frame,
};

pub(crate) const BEGIN: &str = "\x1b[?2026h";
pub(crate) const END: &str = "\x1b[?2026l";
pub(crate) const CLEAR_ROW: &str = "\r\x1b[2K";
const CLEAR_BELOW: &str = "\x1b[J";
pub(crate) use crate::cursor::{HIDE_CURSOR, SHOW_CURSOR};

/// Paint one row: its fill across the whole row, each part in its tone.
/// Plain and bold text on a fill take the fill's own foreground, so the
/// row reads on any terminal background.
pub(crate) fn row(out: &mut String, line: &Line, theme: &Theme) {
    out.push_str(CLEAR_ROW);
    let (ground, on_fill) = theme.fill(line.fill);
    out.push_str(ground);
    for (tone, text) in line.runs() {
        let text = &*writfold_harness_view::tab::shown(text);
        out.push_str(theme.tone(tone));
        if matches!(tone, Tone::Plain | Tone::Strong | Tone::Slant) {
            out.push_str(on_fill);
        }
        if theme.ascii {
            out.push_str(&writfold_harness_view::glyph::plain_text(text));
        } else {
            out.push_str(text);
        }
        if tone == Tone::Slant && !theme.tone(tone).is_empty() {
            out.push_str("\x1b[23m");
        }
        if matches!(
            tone,
            Tone::TabOpen | Tone::TabWait | Tone::TabYes | Tone::TabNo | Tone::ModeOpen
        ) {
            // A tab's background ends with its padding.
            out.push_str("\x1b[49m");
            out.push_str(ground);
        }
    }
    if !ground.is_empty() {
        // Erase to the row's end in the fill's colour.
        out.push_str("\x1b[K");
    }
    out.push_str("\x1b[0m");
}

/// Draw `cells` of the row just written again, reversed: what is selected
/// reads on any fill and without colour.
pub(crate) fn reverse(
    out: &mut String,
    line: &Line,
    cells: &std::ops::Range<usize>,
    (theme, measure): (&Theme, writfold_harness_view::layout::Measure),
) {
    let text = crate::select::slice(&line.text, cells, measure);
    let text = writfold_harness_view::tab::shown(&text).into_owned();
    let text = if theme.ascii {
        writfold_harness_view::glyph::plain_text(&text).to_string()
    } else {
        text
    };
    let column = cells.start.saturating_add(1);
    out.push_str(&format!("\x1b[{column}G\x1b[7m{text}\x1b[0m"));
}

/// What the live region shows now, painted to `W`.
pub struct Inline<W: Write> {
    sink: W,
    theme: Theme,
    painted: Vec<Line>,
    /// The cursor's row below the live region's first row.
    at: usize,
    /// Rows written to the scrollback and the most the live region held:
    /// once they fill the screen, the region ends at its last row.
    /// The screen row the live region starts on, when it is known: asked
    /// of the terminal once at the start, then followed from what is
    /// written. A press on a row means nothing where it is not known.
    top: Option<usize>,
    height: usize,
    /// The full screen's state, when the session has it (#873).
    pub(crate) full: Option<crate::full::Page>,
    /// Bytes written by the last frame, for the frame-size budget.
    pub last_bytes: usize,
}

impl<W: Write> Inline<W> {
    /// A surface in full colour: for tests and load runs, whose bytes
    /// must not depend on the environment.
    pub fn new(sink: W) -> Self {
        Inline::with_theme(sink, Theme::new(Depth::True, false))
    }

    pub fn with_theme(sink: W, theme: Theme) -> Self {
        Inline {
            sink,
            theme,
            painted: Vec::new(),
            at: 0,
            top: None,
            height: 0,
            full: None,
            last_bytes: 0,
        }
    }

    /// Move the cursor to a row of the live region. Going down uses line
    /// feeds, which scroll the screen when the region reaches its bottom.
    fn seek(&mut self, out: &mut String, target: usize) {
        if target < self.at {
            out.push_str(&format!("\x1b[{}A", self.at.saturating_sub(target)));
        }
        for _ in self.at..target {
            out.push('\n');
        }
        self.at = target;
    }

    /// The terminal was resized: its rows may have rewrapped, so nothing
    /// painted below the scrollback can be trusted. Clear the live region;
    /// the next frame repaints it whole. The scrollback is not touched.
    pub fn resized(&mut self) -> io::Result<()> {
        if let Some(full) = self.full.as_mut() {
            full.repaint();
            return Ok(());
        }
        let mut out = String::new();
        self.seek(&mut out, 0);
        out.push_str(CLEAR_ROW);
        out.push_str(CLEAR_BELOW);
        self.painted.clear();
        self.sink.write_all(out.as_bytes())?;
        self.sink.flush()
    }

    /// Write one frame: committed rows first, then the changed live rows.
    pub fn paint(&mut self, frame: Frame) -> io::Result<()> {
        if let Some(full) = self.full.as_mut() {
            let out = full.paint(frame, &self.theme);
            self.last_bytes = out.len();
            return self.raw(&out);
        }
        let mut out = String::from(BEGIN);
        out.push_str(HIDE_CURSOR);
        if !frame.commit.is_empty() {
            self.seek(&mut out, 0);
            for line in &frame.commit {
                row(&mut out, line, &self.theme);
                out.push_str("\r\n");
            }
            out.push_str(CLEAR_BELOW);
            self.painted.clear();
        }
        self.top = self.top.map(|top| top.saturating_add(frame.commit.len()));
        let patches = damage::diff(&self.painted, &frame.live);
        for patch in &patches {
            match patch {
                Patch::Set { row: index, line } => {
                    self.seek(&mut out, *index);
                    row(&mut out, line, &self.theme);
                }
                Patch::Truncate { rows } => {
                    self.seek(&mut out, *rows);
                    out.push_str(CLEAR_ROW);
                    out.push_str(CLEAR_BELOW);
                }
            }
        }
        damage::apply(&mut self.painted, &patches);
        self.follow();
        match frame.cursor {
            Some((row, column)) if row < self.painted.len() => {
                self.seek(&mut out, row);
                out.push_str(&format!(
                    "\r\x1b[{}G{SHOW_CURSOR}",
                    column.saturating_add(1)
                ));
            }
            _ => {
                self.seek(&mut out, 0);
                out.push('\r');
                out.push_str(HIDE_CURSOR);
            }
        }
        out.push_str(END);
        self.last_bytes = out.len();
        self.sink.write_all(out.as_bytes())?;
        self.sink.flush()
    }

    /// The region starts on this screen row (the cursor's, asked of the
    /// terminal before the keys are read).
    pub fn starts_at(&mut self, row: usize, height: usize) {
        self.top = Some(row);
        self.height = height;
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
    fn follow(&mut self) {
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

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Take the whole screen (#873): what was on it comes back at the end.
    pub fn go_full(&mut self, height: usize) -> io::Result<()> {
        self.full = Some(crate::full::Page::new(height, self.theme.measure()));
        crate::terminal::overlay(true);
        self.raw(crate::terminal::ENTER_OVERLAY)
    }

    /// The pager takes the screen or gives it back. The full screen has it
    /// already and only paints itself again.
    pub fn overlay(&mut self, open: bool) -> io::Result<()> {
        if self.full.is_none() {
            crate::terminal::overlay(open);
            self.raw(if open {
                crate::terminal::ENTER_OVERLAY
            } else {
                crate::terminal::LEAVE_OVERLAY
            })?;
        }
        if open { Ok(()) } else { self.resized() }
    }

    /// Write bytes that are not a frame (the pager's overlay), flushed.
    pub fn raw(&mut self, bytes: &str) -> io::Result<()> {
        self.sink.write_all(bytes.as_bytes())?;
        self.sink.flush()
    }

    /// Leave the live region as it is, with the cursor below it.
    pub fn finish(mut self) -> io::Result<W> {
        if self.full.is_some() {
            // The terminal gives the shell's screen back (`Terminal::leave`).
            return Ok(self.sink);
        }
        let mut out = String::new();
        let below = self.painted.len();
        self.seek(&mut out, below);
        out.push('\r');
        self.sink.write_all(out.as_bytes())?;
        self.sink.flush()?;
        Ok(self.sink)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(commit: &[&str], live: &[&str]) -> Frame {
        let lines = |rows: &[&str]| rows.iter().map(|r| Line::new(Tone::Plain, *r)).collect();
        Frame {
            commit: lines(commit),
            live: lines(live),
            fixed: 0,
            cursor: None,
        }
    }

    #[test]
    fn an_unchanged_frame_writes_only_its_markers() -> io::Result<()> {
        let mut screen = Inline::new(Vec::new());
        screen.paint(frame(&[], &["a", "b"]))?;
        let first = screen.last_bytes;
        screen.paint(frame(&[], &["a", "b"]))?;
        assert!(screen.last_bytes < first);
        let markers = BEGIN.len() + 2 * HIDE_CURSOR.len() + 1 + END.len();
        assert_eq!(screen.last_bytes, markers);
        Ok(())
    }

    #[test]
    fn the_region_top_is_followed_and_a_press_names_a_row_of_it() -> io::Result<()> {
        let mut screen = Inline::new(Vec::new());
        assert_eq!(screen.region_row(3), None, "unknown until asked");
        screen.starts_at(10, 20);
        screen.paint(frame(&[], &["a", "b", "c"]))?;
        assert_eq!(screen.region_row(9), None);
        assert_eq!(screen.region_row(10), Some(0));
        assert_eq!(screen.region_row(12), Some(2));
        assert_eq!(screen.region_row(13), None);
        // Two rows committed push the region down; a region that no
        // longer fits scrolls the screen and ends on its last row.
        screen.paint(frame(&["x"; 9], &["a", "b", "c"]))?;
        assert_eq!(screen.region_row(17), Some(0));
        assert_eq!(screen.region_row(19), Some(2));
        // A resize keeps a region that ended on the last row there.
        screen.sized(30);
        assert_eq!(screen.region_row(27), Some(0));
        Ok(())
    }

    #[test]
    fn a_resize_repaints_the_live_region_whole() -> io::Result<()> {
        let mut screen = Inline::new(Vec::new());
        screen.paint(frame(&["kept"], &["a", "b"]))?;
        screen.resized()?;
        screen.paint(frame(&[], &["a", "b"]))?;
        let out = String::from_utf8_lossy(&screen.finish()?).into_owned();
        assert_eq!(
            out.matches("kept").count(),
            1,
            "the scrollback is written once"
        );
        assert_eq!(out.matches('a').count(), 2, "the live row is painted again");
        Ok(())
    }
}
