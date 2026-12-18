//! An inline terminal surface: append to the scrollback, repaint a small
//! live region below it. No alternate screen.
//!
//! The cursor rests on the first row of the live region between frames.
//! One frame is one buffered write inside a synchronized update (DEC mode
//! 2026), so a terminal that supports it never shows a half-drawn frame and
//! one that does not ignores the two markers.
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

/// The terminal, in raw mode, with what the live region shows now.
pub struct Inline {
    painted: Vec<Line>,
    /// The cursor's row below the live region's first row.
    at: usize,
    /// Bytes written by the last frame, for the frame-size budget.
    pub last_bytes: usize,
}

impl Inline {
    pub fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        io::stdout().write_all(b"\x1b[?25l")?;
        Ok(Inline {
            painted: Vec::new(),
            at: 0,
            last_bytes: 0,
        })
    }

    /// Columns to lay out for, and rows on screen.
    pub fn size(&self) -> (usize, usize) {
        let (columns, rows) = terminal::size().unwrap_or((80, 24));
        (
            usize::from(columns).saturating_sub(1).clamp(20, 100),
            usize::from(rows),
        )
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
        let mut stdout = io::stdout().lock();
        stdout.write_all(out.as_bytes())?;
        stdout.flush()
    }

    /// Leave the live region as it is and give the terminal back.
    pub fn leave(mut self) -> io::Result<()> {
        let mut out = String::new();
        let below = self.painted.len();
        self.seek(&mut out, below);
        out.push_str("\r\x1b[?25h");
        let written = io::stdout().write_all(out.as_bytes());
        let flushed = io::stdout().flush();
        let restored = terminal::disable_raw_mode();
        written.and(flushed).and(restored)
    }
}
