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
use crate::moved;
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
    end_of(out, line, 0, theme);
}

/// Paint the new end of a row that shows `was`, when that is all that
/// changed (#1807). False when the whole row is to be written.
pub(crate) fn grown(out: &mut String, was: Option<&Line>, line: &Line, theme: &Theme) -> bool {
    let Some((cut, cells)) = was
        .filter(|_| !theme.ascii)
        .and_then(|was| moved::grew(was, line))
    else {
        return false;
    };
    // With nothing new, only what a copy of the row takes has changed.
    if cut < line.text.len() {
        moved::to_column(out, cells);
        end_of(out, line, cut, theme);
    }
    true
}

/// Paint the row from byte `cut` on, where the cursor is.
fn end_of(out: &mut String, line: &Line, cut: usize, theme: &Theme) {
    let (ground, _) = theme.fill(line.fill);
    out.push_str(ground);
    let mut at = 0_usize;
    for (tone, text) in line.runs() {
        let skip = cut.saturating_sub(at);
        at = at.saturating_add(text.len());
        let Some(text) = text.get(skip..).filter(|text| !text.is_empty()) else {
            continue;
        };
        let text = &*crate::theme::painted(text);
        let (own, over) = theme.run(tone, line.fill);
        out.push_str(own);
        out.push_str(over);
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
            Tone::TabOpen
                | Tone::TabDanger
                | Tone::TabWait
                | Tone::TabYes
                | Tone::TabNo
                | Tone::ModeOpen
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
    (theme, measure): (&Theme, writfold_harness_view::cells::Measure),
) {
    let text = crate::select::slice(&line.text, cells, measure);
    let text = crate::theme::painted(&text).into_owned();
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
    /// How many of the painted rows are the prompt and what is under it.
    fixed: usize,
    /// The screen row the live region starts on, when it is known: asked
    /// of the terminal once at the start, then followed from what is
    /// written. A press on a row means nothing where it is not known.
    top: Option<usize>,
    height: usize,
    /// Something else wrote on the screen, or its size changed: `top` may be
    /// wrong until this many rows more went to the scrollback. By then the
    /// region ends on the last row, wherever it was.
    unsure: usize,
    /// The full screen's state, when the session has it (#873).
    pub(crate) full: Option<crate::full::Page>,
    /// Bytes written by the last frame, for the frame-size budget.
    pub last_bytes: usize,
    /// Whether rows are moved, and a row that grew written from there.
    pub moves: bool,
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
            fixed: 0,
            top: None,
            height: 0,
            unsure: 0,
            full: None,
            last_bytes: 0,
            moves: true,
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
        self.unsure = self.height;
        self.sink.write_all(out.as_bytes())?;
        self.sink.flush()
    }

    /// Write one frame: committed rows first, then the changed live rows.
    pub fn paint(&mut self, frame: Frame) -> io::Result<()> {
        if let Some(full) = self.full.as_mut() {
            let out = full.paint(frame, &self.theme, self.moves);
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
        let rows = frame.commit.len();
        self.top = self.top.map(|top| top.saturating_add(rows));
        if self.unsure > 0 {
            self.unsure = self.unsure.saturating_sub(rows);
            if self.unsure == 0 {
                // `follow` puts it where the region ends on the last row.
                self.top = Some(self.height);
            }
        }
        self.shift(&mut out, &frame);
        let patches = damage::diff(&self.painted, &frame.live);
        for patch in &patches {
            match patch {
                Patch::Set { row: index, line } => {
                    self.seek(&mut out, *index);
                    let was = self.painted.get(*index).filter(|_| self.moves);
                    if !grown(&mut out, was, line, &self.theme) {
                        row(&mut out, line, &self.theme);
                    }
                }
                Patch::Truncate { rows } => {
                    self.seek(&mut out, *rows);
                    out.push_str(CLEAR_ROW);
                    out.push_str(CLEAR_BELOW);
                }
            }
        }
        damage::apply(&mut self.painted, &patches);
        self.fixed = frame.fixed;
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

    /// Let the terminal move the rows that only changed place (#1807). Not
    /// where the region's place is not known, nor from the screen's first
    /// row, where some terminals keep a deleted line as history.
    fn shift(&mut self, out: &mut String, frame: &Frame) {
        let placed = self.unsure == 0 && self.top.is_some_and(|top| top > 0);
        if !self.moves || !placed || self.painted.is_empty() {
            return;
        }
        let blank = Line::new(Tone::Plain, "");
        let was = self.painted.len().saturating_sub(self.fixed);
        let open = frame.live.len().saturating_sub(frame.fixed);
        let more = open.saturating_sub(was);
        let under = self.painted.get(was..).unwrap_or_default();
        if more > 0 && frame.fixed == self.fixed && moved::worth(under) {
            // The rows are made under the region first: there the screen
            // scrolls if it has to, as it does for any row that is added.
            let last = frame.live.len().saturating_sub(1);
            self.seek(out, last);
            self.seek(out, was);
            out.push_str(&format!("\x1b[0m\x1b[{more}L"));
            self.painted
                .splice(was..was, std::iter::repeat_n(blank, more));
        } else if open == was {
            let now = frame.live.get(..open).unwrap_or_default();
            let Some(rows) = self.painted.get_mut(..open) else {
                return;
            };
            let Some(moved) = moved::between(rows, now, |row| row.text.len()) else {
                return;
            };
            moved::apply(rows, moved, &blank);
            out.push_str("\x1b[0m");
            for (row, step) in moved::steps(moved, open) {
                self.seek(out, row);
                out.push_str(&step);
            }
        }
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
        if open {
            return Ok(());
        }
        // The terminal puts the screen back as it was: the place holds.
        let unsure = self.unsure;
        self.resized()?;
        self.unsure = unsure;
        Ok(())
    }

    /// Write bytes that are not a frame (the pager's overlay), flushed.
    pub fn raw(&mut self, bytes: &str) -> io::Result<()> {
        self.sink.write_all(bytes.as_bytes())?;
        self.sink.flush()
    }

    /// What was written so far.
    #[cfg(test)]
    pub fn wrote(&self) -> &W {
        &self.sink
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

mod place;
#[cfg(test)]
mod tests;
