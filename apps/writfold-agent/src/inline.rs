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

/// Prefix of `text` that fits whole glyphs inside `room` cells (#1799).
/// A glyph that does not fit whole is not drawn, and nothing after it is
/// (`Place.lean`: `clip_cells`, `clip_is_a_beginning`, `clip_fits`).
pub(crate) fn clip_str(
    text: &str,
    room: usize,
    measure: writfold_harness_view::cells::Measure,
) -> (&str, usize) {
    let mut used = 0_usize;
    let mut cut = 0_usize;
    for (at, ch) in text.char_indices() {
        let wide = measure(ch);
        if used.saturating_add(wide) > room {
            break;
        }
        used = used.saturating_add(wide);
        cut = at.saturating_add(ch.len_utf8());
    }
    (text.get(..cut).unwrap_or(""), used)
}

/// Paint one row: its fill across the whole row, each part in its tone,
/// clipped to `max_width` cells when known (#1799).
/// Plain and bold text on a fill take the fill's own foreground, so the
/// row reads on any terminal background.
pub(crate) fn row(out: &mut String, line: &Line, max_width: Option<usize>, theme: &Theme) {
    out.push_str(CLEAR_ROW);
    end_of(out, line, 0, 0, max_width, theme);
}

/// Paint the new end of a row that shows `was`, when that is all that
/// changed (#1807). False when the whole row is to be written.
pub(crate) fn grown(
    out: &mut String,
    was: Option<&Line>,
    line: &Line,
    max_width: Option<usize>,
    theme: &Theme,
) -> bool {
    let Some((cut, cells)) = was
        .filter(|_| !theme.ascii)
        .and_then(|was| moved::grew(was, line))
    else {
        return false;
    };
    if max_width.is_some_and(|limit| cells >= limit) {
        return true;
    }
    // With nothing new, only what a copy of the row takes has changed.
    if cut < line.text.len() {
        moved::to_column(out, cells);
        end_of(out, line, cut, cells, max_width, theme);
    }
    true
}

/// Paint the row from byte `cut` on, where the cursor is at column `start_col`.
fn end_of(
    out: &mut String,
    line: &Line,
    cut: usize,
    start_col: usize,
    max_width: Option<usize>,
    theme: &Theme,
) {
    let (ground, _) = theme.fill(line.fill);
    out.push_str(ground);
    let measure: writfold_harness_view::cells::Measure =
        if theme.ascii { |_| 1 } else { theme.measure() };
    let mut used = start_col;
    let mut at = 0_usize;
    for (tone, text) in line.runs() {
        let skip = cut.saturating_sub(at);
        at = at.saturating_add(text.len());
        let Some(text) = text.get(skip..).filter(|text| !text.is_empty()) else {
            continue;
        };
        let text = crate::theme::painted(text);
        let shown: std::borrow::Cow<'_, str> = if theme.ascii {
            std::borrow::Cow::Owned(writfold_harness_view::glyph::plain_text(&text))
        } else {
            text
        };
        let (piece, clipped) = match max_width {
            Some(limit) => {
                let room = limit.saturating_sub(used);
                if room == 0 {
                    break;
                }
                let (slice, taken) = clip_str(&shown, room, measure);
                if slice.is_empty() {
                    break;
                }
                used = used.saturating_add(taken);
                (slice, slice.len() < shown.len())
            }
            None => (&*shown, false),
        };
        let (own, over) = theme.run(tone, line.fill);
        out.push_str(own);
        out.push_str(over);
        out.push_str(piece);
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
        if clipped {
            break;
        }
    }
    if !ground.is_empty() && max_width.is_none_or(|limit| used < limit) {
        // Erase to the row's end in the fill's colour (skip at column W so
        // pending-wrap does not erase the last glyph).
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
    max_width: Option<usize>,
    (theme, measure): (&Theme, writfold_harness_view::cells::Measure),
) {
    let clamped = match max_width {
        Some(limit) if cells.start >= limit => return,
        Some(limit) => cells.start..cells.end.min(limit),
        None => cells.clone(),
    };
    let text = crate::select::slice(&line.text, &clamped, measure);
    let text = crate::theme::painted(&text).into_owned();
    let text = if theme.ascii {
        writfold_harness_view::glyph::plain_text(&text).to_string()
    } else {
        text
    };
    let shown = match max_width {
        Some(limit) => {
            let m: writfold_harness_view::cells::Measure =
                if theme.ascii { |_| 1 } else { measure };
            clip_str(&text, limit.saturating_sub(clamped.start), m).0
        }
        None => text.as_str(),
    };
    let column = clamped.start.saturating_add(1);
    out.push_str(&format!("\x1b[{column}G\x1b[7m{shown}\x1b[0m"));
}

/// What the live region shows now, painted to `W`.
pub struct Inline<W: Write> {
    sink: W,
    theme: Theme,
    painted: Vec<Line>,
    /// Whether a frame has been painted since the last clear/resize (#1794).
    had_frame: bool,
    /// Cursor position (row, column) painted on the last inline frame (#1794).
    last_cursor: Option<(usize, usize)>,
    /// Live region length reported by the dedicated writer thread (#1794).
    reported_len: Option<usize>,
    /// The cursor's row below the live region's first row.
    at: usize,
    /// How many of the painted rows are the prompt and what is under it.
    fixed: usize,
    /// The screen row the live region starts on, when it is known: asked
    /// of the terminal once at the start, then followed from what is
    /// written. A press on a row means nothing where it is not known.
    top: Option<usize>,
    height: usize,
    /// Terminal width in columns for clipping painted rows (#1799).
    width: Option<usize>,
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
            had_frame: false,
            last_cursor: None,
            reported_len: None,
            at: 0,
            fixed: 0,
            top: None,
            height: 0,
            width: None,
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
        self.had_frame = false;
        self.last_cursor = None;
        self.unsure = self.height;
        self.sink.write_all(out.as_bytes())?;
        self.sink.flush()
    }

    /// Write one full-screen frame backed by zero-clone open-row lookup (#1800)
    /// with per-row [`RowMeta`] for resize place survival (#1798) and paste copy
    /// expansion (#1467). Returns `true` if a selection was dropped on block replacement.
    pub fn paint_full_with_meta<'a>(
        &mut self,
        frame: Frame,
        commit_meta: Vec<writfold_harness_view::place::RowMeta>,
        open_len: usize,
        open_at: &'a dyn Fn(usize) -> Option<&'a Line>,
        open_meta: &'a dyn Fn(usize) -> Option<&'a writfold_harness_view::place::RowMeta>,
    ) -> io::Result<bool> {
        if let Some(full) = self.full.as_mut() {
            let (out, dropped) = full.paint_indexed_with_meta(
                frame,
                commit_meta,
                open_len,
                open_at,
                open_meta,
                &self.theme,
                self.moves,
            );
            self.last_bytes = out.len();
            if !out.is_empty() {
                self.raw(&out)?;
            }
            return Ok(dropped);
        }
        self.paint(frame)?;
        Ok(false)
    }

    /// Write one frame: committed rows first, then the changed live rows.
    /// Writes 0 bytes when rows and cursor are unchanged (#1794).
    pub fn paint(&mut self, frame: Frame) -> io::Result<()> {
        if let Some(full) = self.full.as_mut() {
            let out = full.paint(frame, &self.theme, self.moves);
            self.last_bytes = out.len();
            return if out.is_empty() {
                Ok(())
            } else {
                self.raw(&out)
            };
        }
        let next_cursor = frame.cursor.filter(|&(row, _)| row < frame.live.len());
        if self.unchanged(&frame, next_cursor) {
            self.last_bytes = 0;
            return Ok(());
        }
        let mut out = String::from(BEGIN);
        out.push_str(HIDE_CURSOR);
        if !frame.commit.is_empty() {
            self.seek(&mut out, 0);
            for line in &frame.commit {
                row(&mut out, line, self.width, &self.theme);
                out.push_str("\r\n");
            }
            out.push_str(CLEAR_BELOW);
            self.painted.clear();
        }
        self.advance_top(frame.commit.len());
        self.shift(&mut out, &frame);
        let patches = damage::diff(&self.painted, &frame.live);
        for patch in &patches {
            match patch {
                Patch::Set { row: index, line } => {
                    self.seek(&mut out, *index);
                    let was = self.painted.get(*index).filter(|_| self.moves);
                    if !grown(&mut out, was, line, self.width, &self.theme) {
                        row(&mut out, line, self.width, &self.theme);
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
        self.place_cursor(&mut out, next_cursor);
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
        let mut page = crate::full::Page::new(height, self.theme.measure());
        if let Some(width) = self.width {
            page.set_width(width);
        }
        self.full = Some(page);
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
