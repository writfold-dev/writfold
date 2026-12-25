use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_segmentation::UnicodeSegmentation;
use writfold_harness_view::paths::{self, Picked, Word};

// Never interpret terminal escapes, carriage returns or bidi overrides as UI.
pub fn clean(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\n' => c,
            '\t' => ' ',
            '\u{061c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => '�',
            c if c.is_control() => '�',
            _ => c,
        })
        .collect()
}

/// The most bytes one draft holds: about 64,000 tokens, a quarter of a
/// large context. A paste past it is refused whole and said so.
pub const MOST: usize = 256 * 1024;

#[derive(Default)]
pub struct Draft {
    text: String,
    cursor: usize,
    /// The bytes no key typed: pasted, recalled or put there (#1043).
    pasted: Vec<(usize, usize)>,
    /// The words that are paths, each with its place.
    marks: Vec<(usize, usize, Picked)>,
    /// The `@` Esc closed the list on.
    closed: Option<usize>,
    /// What the last deletion took (#917).
    killed: keys::Killed,
}

impl Draft {
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn before(&self) -> &str {
        self.text.get(..self.cursor).unwrap_or_default()
    }

    fn next(&self) -> usize {
        self.text
            .grapheme_indices(true)
            .find(|(i, _)| *i > self.cursor)
            .map_or(self.text.len(), |(i, _)| i)
    }

    fn previous(&self) -> usize {
        self.before()
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    /// Put text no key typed at the cursor; false when it does not fit, and
    /// nothing is put then.
    pub fn insert(&mut self, input: &str) -> bool {
        self.put(input, true)
    }

    fn put(&mut self, input: &str, pasted: bool) -> bool {
        let text = clean(&input.replace("\r\n", "\n").replace('\r', "\n"));
        if self.text.len().saturating_add(text.len()) > MOST {
            return false;
        }
        let start = self.cursor;
        self.replace(start, start, &text);
        if pasted && !text.is_empty() {
            self.pasted.push((start, start.saturating_add(text.len())));
        }
        let end = start.saturating_add(text.len());
        // Inserting a joiner can combine the graphemes on both sides.
        self.cursor = self
            .text
            .grapheme_indices(true)
            .find(|(i, _)| *i >= end)
            .map_or(self.text.len(), |(i, _)| i);
        true
    }

    /// Whether the cursor is on the draft's last row (its own lines, not
    /// the terminal's wrapping).
    pub fn on_last_row(&self) -> bool {
        !self
            .text
            .get(self.cursor..)
            .unwrap_or_default()
            .contains('\n')
    }

    /// Move the cursor one row up or down, to the same column in cells of
    /// characters; the first row has none above and the last none below.
    pub fn vertical(&mut self, down: bool) {
        let before = self.before();
        let column = before
            .rsplit('\n')
            .next()
            .map_or(0, |row| row.chars().count());
        let row_start = |from: usize| self.text.get(..from).and_then(|t| t.rfind('\n'));
        let (start, end) = if down {
            let Some(newline) = self.text.get(self.cursor..).and_then(|t| t.find('\n')) else {
                return;
            };
            let start = self.cursor.saturating_add(newline).saturating_add(1);
            let rest = self.text.get(start..).unwrap_or_default();
            (
                start,
                start.saturating_add(rest.find('\n').unwrap_or(rest.len())),
            )
        } else {
            let Some(here) = row_start(self.cursor) else {
                return;
            };
            let start = row_start(here).map_or(0, |at| at.saturating_add(1));
            (start, here)
        };
        let row = self.text.get(start..end).unwrap_or_default();
        let at = row
            .char_indices()
            .nth(column)
            .map_or(row.len(), |(at, _)| at);
        self.cursor = start.saturating_add(at);
    }

    pub fn key(&mut self, key: KeyEvent) -> bool {
        if let Some(edit) = keys::table(key) {
            return self.apply(edit);
        }
        match key.code {
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                return self.put(&c.to_string(), false);
            }
            KeyCode::Enter => return self.enter(key),
            KeyCode::Up => self.vertical(false),
            KeyCode::Down => self.vertical(true),
            KeyCode::Backspace => {
                let start = self.previous();
                self.replace(start, self.cursor, "");
                self.cursor = start;
            }
            KeyCode::Esc => *self = Self::default(),
            _ => {}
        }
        true
    }
}

mod keys;
mod places;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_clusters_and_keep_a_rejected_paste_out() {
        let mut draft = Draft::default();
        assert!(draft.insert("é👩‍💻a\u{301}界"));
        for code in [KeyCode::Left, KeyCode::Backspace, KeyCode::Backspace] {
            assert!(draft.key(KeyEvent::new(code, KeyModifiers::NONE)));
        }
        assert!(!draft.insert(&"x".repeat(MOST)));
        assert_eq!(draft.before(), "é");
        assert_eq!(draft.text(), "é界");
    }

    #[test]
    fn hostile_output_is_inert() {
        assert_eq!(
            clean("\x1b]52;c;a\x07\r\u{009b}\u{202e}\n"),
            "�]52;c;a����\n"
        );
    }
}
