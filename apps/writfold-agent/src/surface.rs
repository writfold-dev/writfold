//! The bottom of the live region: a rule, the prompt, a rule and two
//! footer lines, and where the cursor rests. The prompt's text comes from
//! the editor on the input thread ([`crate::edge`]); this side only lays
//! it out, so painting never waits on typing and typing never waits on
//! painting.
//!
//! The prompt wraps by cell, not by word, so the rows of the text before
//! the cursor are the first rows of the whole text and the cursor is
//! found by laying out only what precedes it.
use crate::edge::{Input, Page};
use writfold_harness_view::{
    layout::{self, Measure, Room},
    line::{Line, Tone},
    live::Frame,
};

/// The most prompt rows shown; a longer prompt scrolls to its cursor.
pub const PROMPT_ROWS: usize = 6;
/// Rows the prompt's frame takes besides the prompt itself: two rules
/// and two footer lines.
pub const CHROME_ROWS: usize = 4;

/// What one input asks of the loop, once the surface has taken it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// The prompt changed: paint it now.
    Repaint,
    Submit(String),
    Interrupt,
    Quit,
    Resized,
    Page(Page),
}

/// The prompt as last edited, and the footer's two lines.
#[derive(Debug, Default)]
pub struct Surface {
    draft: String,
    cursor: usize,
    /// Where the session is: model, path, branch, context. Only what is
    /// known; nothing is invented.
    pub place: String,
}

/// Rows of `text` no wider than `width` cells, cut by character.
fn hard_wrap(text: &str, width: usize, measure: Measure) -> Vec<String> {
    let width = width.max(1);
    let mut rows = vec![String::new()];
    let mut used = 0_usize;
    for letter in text.chars() {
        if letter == '\n' {
            rows.push(String::new());
            used = 0;
            continue;
        }
        let wide = measure(letter);
        if used.saturating_add(wide) > width && used > 0 {
            rows.push(String::new());
            used = 0;
        }
        if let Some(row) = rows.last_mut() {
            row.push(letter);
        }
        used = used.saturating_add(wide);
    }
    rows
}

/// The cursor's row and column (in cells) in the wrapped text.
fn caret(before: &str, width: usize, measure: Measure) -> (usize, usize) {
    let rows = hard_wrap(before, width, measure);
    let row = rows.len().saturating_sub(1);
    let column: usize = rows
        .last()
        .map_or(0, |last| last.chars().map(measure).sum());
    if column >= width.max(1) {
        (row.saturating_add(1), 0)
    } else {
        (row, column)
    }
}

impl Surface {
    pub fn new(place: impl Into<String>) -> Self {
        Surface {
            place: place.into(),
            ..Surface::default()
        }
    }

    /// Take one input. Edits are applied here; the rest goes to the loop.
    pub fn take(&mut self, input: Input) -> Outcome {
        match input {
            Input::Draft { text, cursor } => {
                self.cursor = cursor.min(text.len());
                self.draft = text;
                Outcome::Repaint
            }
            Input::Submit(text) => Outcome::Submit(text),
            Input::Interrupt => Outcome::Interrupt,
            Input::Quit => Outcome::Quit,
            Input::Resize => Outcome::Resized,
            Input::Page(page) => Outcome::Page(page),
        }
    }

    /// Add the prompt and the footer below `frame`'s live rows, with the
    /// cursor on the prompt. `activity` is the footer's second line.
    pub fn frame(&self, mut frame: Frame, width: usize, measure: Measure, activity: &str) -> Frame {
        let inner = width.saturating_sub(2);
        let mut rows = hard_wrap(&self.draft, inner, measure);
        let before = self.draft.get(..self.cursor).unwrap_or_default();
        let (row, column) = caret(before, inner, measure);
        if row >= rows.len() {
            rows.push(String::new());
        }
        let skip = row.saturating_add(1).saturating_sub(PROMPT_ROWS);
        let rule = Line::new(Tone::Dim, "─".repeat(width));
        frame.live.push(rule.clone());
        let top = frame.live.len();
        for (index, text) in rows.into_iter().enumerate().skip(skip).take(PROMPT_ROWS) {
            let gutter = if index == 0 { "❯ " } else { "  " };
            frame
                .live
                .push(Line::new(Tone::Plain, format!("{gutter}{text}")));
        }
        frame.live.push(rule);
        let room = Room { width, measure };
        let place = layout::fit(&format!("  {}", self.place), room);
        frame.live.push(Line::new(Tone::Dim, place));
        let doing = layout::fit(&format!("  {activity}"), room);
        frame.live.push(Line::new(Tone::Dim, doing));
        frame.cursor = Some((
            top.saturating_add(row.saturating_sub(skip)),
            column.saturating_add(2),
        ));
        frame
    }
}

/// The footer's hints, after what the session is doing.
pub fn activity(doing: &str) -> String {
    format!("{doing} · esc interrupt · ctrl+o output · ctrl+c clear, again to exit")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(letter: char) -> usize {
        if letter == '界' { 2 } else { 1 }
    }

    fn typed(text: &str, cursor: usize) -> Surface {
        let mut surface = Surface::new("scripted mock");
        surface.take(Input::Draft {
            text: text.into(),
            cursor,
        });
        surface
    }

    #[test]
    fn the_cursor_follows_wide_letters_and_wraps() {
        let frame = typed("ab界", "ab界".len()).frame(Frame::default(), 8, wide, "idle");
        assert_eq!(frame.live.get(1).map(|l| l.text.as_str()), Some("❯ ab界"));
        assert_eq!(frame.cursor, Some((1, 6)));
        // Six cells of room: a full first row puts the cursor on the next.
        let frame = typed("abcdef", 6).frame(Frame::default(), 8, wide, "idle");
        assert_eq!(frame.cursor, Some((2, 2)));
        assert_eq!(frame.live.get(2).map(|l| l.text.as_str()), Some("  "));
    }

    #[test]
    fn the_footer_never_wraps() {
        let frame = typed("", 0).frame(Frame::default(), 20, wide, "a long activity line");
        for line in &frame.live {
            assert!(line.text.chars().map(wide).sum::<usize>() <= 20, "{line:?}");
        }
    }

    #[test]
    fn a_wide_letter_that_does_not_fit_moves_whole() {
        assert_eq!(hard_wrap("abc界", 4, wide), ["abc", "界"]);
        assert_eq!(hard_wrap("a\n\nb", 4, wide), ["a", "", "b"]);
    }

    #[test]
    fn a_long_prompt_scrolls_to_its_cursor_and_the_footer_stays() {
        let text = "line\n".repeat(20);
        let frame = typed(&text, text.len()).frame(Frame::default(), 40, wide, "idle");
        assert_eq!(frame.live.len(), PROMPT_ROWS + CHROME_ROWS);
        assert_eq!(frame.cursor, Some((PROMPT_ROWS, 2)));
        assert!(frame.live.last().is_some_and(|l| l.text.contains("idle")));
    }
}
