//! An inline terminal surface: append to the scrollback, repaint a small
//! live region below it. No alternate screen.
//!
//! The cursor rests on the first row of the live region between frames.
//! One frame is one buffered write inside a synchronized update (DEC mode
//! 2026), so a terminal that supports it never shows a half-drawn frame and
//! one that does not ignores the two markers. [`Inline`] writes to any
//! `Write`, so a load test can measure it without a terminal;
//! [`Terminal`] owns the terminal's mode and gives it back on every exit
//! path, a panic included.
use ratatui::crossterm::terminal;
use std::io::{self, Write};
use writfold_harness_view::{
    damage::{self, Patch},
    line::{Line, Tone},
    live::Frame,
};

const BEGIN: &str = "\x1b[?2026h";
const END: &str = "\x1b[?2026l";
const CLEAR_ROW: &str = "\r\x1b[2K";
const CLEAR_BELOW: &str = "\x1b[J";
const HIDE_CURSOR: &str = "\x1b[?25l";
const SHOW_CURSOR: &str = "\x1b[?25h";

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

fn row(out: &mut String, line: &Line) {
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
        self.seek(&mut out, 0);
        out.push('\r');
        out.push_str(END);
        self.last_bytes = out.len();
        self.sink.write_all(out.as_bytes())?;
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

/// Give the terminal back: cursor shown, raw mode off. Safe to run twice.
fn restore() {
    let mut stdout = io::stdout();
    let _ = stdout.write_all(SHOW_CURSOR.as_bytes());
    let _ = stdout.flush();
    let _ = terminal::disable_raw_mode();
}

/// The terminal in raw mode, given back when this is dropped, when the
/// process panics on any thread, or by [`Terminal::leave`].
pub struct Terminal {
    left: bool,
}

impl Terminal {
    pub fn enter() -> io::Result<Self> {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore();
            previous(info);
        }));
        terminal::enable_raw_mode()?;
        io::stdout().write_all(HIDE_CURSOR.as_bytes())?;
        Ok(Terminal { left: false })
    }

    /// Columns to lay out for, and rows on screen.
    pub fn size(&self) -> (usize, usize) {
        let (columns, rows) = terminal::size().unwrap_or((80, 24));
        (
            usize::from(columns).saturating_sub(1).clamp(20, 100),
            usize::from(rows),
        )
    }

    pub fn leave(mut self) {
        restore();
        self.left = true;
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if !self.left {
            restore();
        }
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
        }
    }

    #[test]
    fn an_unchanged_frame_writes_only_its_markers() -> io::Result<()> {
        let mut screen = Inline::new(Vec::new());
        screen.paint(frame(&[], &["a", "b"]))?;
        let first = screen.last_bytes;
        screen.paint(frame(&[], &["a", "b"]))?;
        assert!(screen.last_bytes < first);
        assert_eq!(screen.last_bytes, BEGIN.len() + 1 + END.len());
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
