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
pub(crate) const HIDE_CURSOR: &str = "\x1b[?25l";
pub(crate) const SHOW_CURSOR: &str = "\x1b[?25h";

fn paint(tone: Tone) -> &'static str {
    match tone {
        Tone::Plain => "",
        Tone::Dim => "\x1b[2m",
        Tone::Accent => "\x1b[36m",
        Tone::Good => "\x1b[32m",
        Tone::Bad => "\x1b[31m",
        Tone::Warn => "\x1b[33m",
    }
}

pub(crate) fn row(out: &mut String, line: &Line) {
    out.push_str(CLEAR_ROW);
    out.push_str(paint(line.tone));
    out.push_str(&line.text);
    out.push_str("\x1b[0m");
}

/// What the live region shows now, painted to `W`.
pub struct Inline<W: Write> {
    sink: W,
    painted: Vec<Line>,
    /// The cursor's row below the live region's first row.
    at: usize,
    /// Bytes written by the last frame, for the frame-size budget.
    pub last_bytes: usize,
}

impl<W: Write> Inline<W> {
    pub fn new(sink: W) -> Self {
        Inline {
            sink,
            painted: Vec::new(),
            at: 0,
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
        let mut out = String::from(BEGIN);
        out.push_str(HIDE_CURSOR);
        if !frame.commit.is_empty() {
            self.seek(&mut out, 0);
            for line in &frame.commit {
                row(&mut out, line);
                out.push_str("\r\n");
            }
            out.push_str(CLEAR_BELOW);
            self.painted.clear();
        }
        let patches = damage::diff(&self.painted, &frame.live);
        for patch in &patches {
            match patch {
                Patch::Set { row: index, line } => {
                    self.seek(&mut out, *index);
                    row(&mut out, line);
                }
                Patch::Truncate { rows } => {
                    self.seek(&mut out, *rows);
                    out.push_str(CLEAR_ROW);
                    out.push_str(CLEAR_BELOW);
                }
            }
        }
        damage::apply(&mut self.painted, &patches);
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

    /// Write bytes that are not a frame (the pager's overlay), flushed.
    pub fn raw(&mut self, bytes: &str) -> io::Result<()> {
        self.sink.write_all(bytes.as_bytes())?;
        self.sink.flush()
    }

    /// Leave the live region as it is, with the cursor below it.
    pub fn finish(mut self) -> io::Result<W> {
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
