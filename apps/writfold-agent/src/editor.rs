use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_segmentation::UnicodeSegmentation;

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

#[derive(Default)]
pub struct Draft {
    text: String,
    cursor: usize,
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

    pub fn insert(&mut self, input: &str) -> bool {
        let text = clean(&input.replace("\r\n", "\n").replace('\r', "\n"));
        if self.text.len().saturating_add(text.len()) > 8192 {
            return false;
        }
        self.text.insert_str(self.cursor, &text);
        let end = self.cursor.saturating_add(text.len());
        // Inserting a joiner can combine the graphemes on both sides.
        self.cursor = self
            .text
            .grapheme_indices(true)
            .find(|(i, _)| *i >= end)
            .map_or(self.text.len(), |(i, _)| i);
        true
    }

    pub fn key(&mut self, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                return self.insert(&c.to_string());
            }
            KeyCode::Enter => return self.insert("\n"),
            KeyCode::Left => self.cursor = self.previous(),
            KeyCode::Right => self.cursor = self.next(),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.text.len(),
            KeyCode::Backspace => {
                let start = self.previous();
                self.text.replace_range(start..self.cursor, "");
                self.cursor = start;
            }
            KeyCode::Delete => self.text.replace_range(self.cursor..self.next(), ""),
            KeyCode::Esc => *self = Self::default(),
            _ => {}
        }
        true
    }
}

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
        assert!(!draft.insert(&"x".repeat(8192)));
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
