//! The keys of a shell's line editor (#917), as the table in the final
//! design ("The prompt editor's keys"). A line is a line the operator
//! wrote, not a row the terminal wrapped. A word is a run of letters,
//! digits and `_`; `Ctrl+W` goes to the last blank, so it takes a whole
//! path. Every step is by grapheme.
use super::{Draft, Picked};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_segmentation::UnicodeSegmentation;

/// What a key of the table does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Edit {
    TextStart,
    TextEnd,
    LineStart,
    LineEnd,
    Back,
    Forward,
    WordBack,
    WordForward,
    KillBlank,
    KillWordBack,
    KillWordForward,
    KillLineStart,
    KillLineEnd,
    PutBack,
    Delete,
    Newline,
}

/// The table, with the other forms a terminal sends a key in.
pub(super) fn table(key: KeyEvent) -> Option<Edit> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    Some(match key.code {
        KeyCode::Char(letter) if ctrl && !alt => match letter {
            'a' => Edit::LineStart,
            'e' => Edit::LineEnd,
            'b' => Edit::Back,
            'f' => Edit::Forward,
            'w' => Edit::KillBlank,
            'u' => Edit::KillLineStart,
            'k' => Edit::KillLineEnd,
            'y' => Edit::PutBack,
            'd' => Edit::Delete,
            'j' => Edit::Newline,
            _ => return None,
        },
        // A capital is the same key with caps lock on.
        KeyCode::Char(letter) if alt && !ctrl => match letter.to_ascii_lowercase() {
            'b' => Edit::WordBack,
            'f' => Edit::WordForward,
            'd' => Edit::KillWordForward,
            _ => return None,
        },
        // `Esc Ctrl+H`: Alt+Backspace where Backspace sends `^H`.
        KeyCode::Char('h') if alt && ctrl => Edit::KillWordBack,
        KeyCode::Backspace if alt => Edit::KillWordBack,
        KeyCode::Left if ctrl => Edit::WordBack,
        KeyCode::Right if ctrl => Edit::WordForward,
        KeyCode::Left => Edit::Back,
        KeyCode::Right => Edit::Forward,
        KeyCode::Home if ctrl => Edit::TextStart,
        KeyCode::End if ctrl => Edit::TextEnd,
        KeyCode::Home => Edit::LineStart,
        KeyCode::End => Edit::LineEnd,
        KeyCode::Delete => Edit::Delete,
        _ => return None,
    })
}

/// What the last deletion of more than one character took, and the paths
/// that were whole in it.
#[derive(Default)]
pub(super) struct Killed {
    text: String,
    marks: Vec<(usize, usize, Picked)>,
}

fn in_word(grapheme: &str) -> bool {
    grapheme
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
}

fn blank(grapheme: &str) -> bool {
    grapheme.chars().all(char::is_whitespace)
}

impl Draft {
    /// Back from `from` over the graphemes that are `of` a kind.
    fn back_over(&self, from: usize, of: impl Fn(&str) -> bool) -> usize {
        let before = self.text.get(..from).unwrap_or_default();
        (before.grapheme_indices(true).rev())
            .take_while(|(_, grapheme)| of(grapheme))
            .last()
            .map_or(from, |(at, _)| at)
    }

    /// Forward from `from` over the graphemes that are `of` a kind.
    fn forward_over(&self, from: usize, of: impl Fn(&str) -> bool) -> usize {
        let after = self.text.get(from..).unwrap_or_default();
        let taken: usize = (after.graphemes(true))
            .take_while(|grapheme| of(grapheme))
            .map(str::len)
            .sum();
        from.saturating_add(taken)
    }

    fn word_back(&self) -> usize {
        let end = self.back_over(self.cursor, |g| !in_word(g));
        self.back_over(end, in_word)
    }

    fn word_forward(&self) -> usize {
        let start = self.forward_over(self.cursor, |g| !in_word(g));
        self.forward_over(start, in_word)
    }

    fn line_start(&self) -> usize {
        (self.before().rfind('\n')).map_or(0, |at| at.saturating_add(1))
    }

    fn line_end(&self) -> usize {
        let after = self.text.get(self.cursor..).unwrap_or_default();
        self.cursor
            .saturating_add(after.find('\n').unwrap_or(after.len()))
    }

    /// Delete `from..to` and keep it, to be put back.
    fn kill(&mut self, from: usize, to: usize) {
        let Some(text) = self.text.get(from..to).filter(|text| !text.is_empty()) else {
            return;
        };
        let marks = (self.marks.iter())
            .filter(|(a, b, _)| *a >= from && *b <= to)
            .map(|(a, b, path)| {
                let within = |byte: usize| byte.saturating_sub(from);
                (within(*a), within(*b), path.clone())
            })
            .collect();
        self.killed = Killed {
            text: text.to_owned(),
            marks,
        };
        self.replace(from, to, "");
        self.cursor = from;
    }

    /// Put back what was last deleted. It opens no file list, and a path
    /// that was whole in it is picked again.
    fn put_back(&mut self) -> bool {
        let (at, text) = (self.cursor, self.killed.text.clone());
        if !self.put(&text, true) {
            return false;
        }
        for (a, b, path) in self.killed.marks.clone() {
            self.mark(at.saturating_add(a), at.saturating_add(b), path);
        }
        self.unglue();
        true
    }

    /// A new line. After a `\` typed to ask for one, the `\` goes.
    fn newline(&mut self, continued: bool) -> bool {
        if continued && self.continues() {
            let at = self.cursor.saturating_sub(1);
            self.replace(at, self.cursor, "");
            self.cursor = at;
        }
        self.put("\n", false)
    }

    /// Whether Enter here is a new line: a `\` stands before the cursor.
    pub fn continues(&self) -> bool {
        self.before().ends_with('\\')
    }

    /// Enter, when the prompt is not sent by it.
    pub(super) fn enter(&mut self, key: KeyEvent) -> bool {
        self.newline(!key.modifiers.contains(KeyModifiers::ALT))
    }

    /// Do what a key of the table does; false when the text is full.
    pub(super) fn apply(&mut self, edit: Edit) -> bool {
        match edit {
            Edit::TextStart => self.cursor = 0,
            Edit::TextEnd => self.cursor = self.text.len(),
            Edit::LineStart => self.cursor = self.line_start(),
            Edit::LineEnd => self.cursor = self.line_end(),
            Edit::Back => self.cursor = self.previous(),
            Edit::Forward => self.cursor = self.next(),
            Edit::WordBack => self.cursor = self.word_back(),
            Edit::WordForward => self.cursor = self.word_forward(),
            Edit::KillBlank => {
                let end = self.back_over(self.cursor, blank);
                self.kill(self.back_over(end, |g| !blank(g)), self.cursor);
            }
            Edit::KillWordBack => self.kill(self.word_back(), self.cursor),
            Edit::KillWordForward => self.kill(self.cursor, self.word_forward()),
            Edit::KillLineStart => self.kill(self.line_start(), self.cursor),
            Edit::KillLineEnd => self.kill(self.cursor, self.line_end()),
            Edit::PutBack => return self.put_back(),
            Edit::Delete => self.replace(self.cursor, self.next(), ""),
            Edit::Newline => return self.newline(false),
        }
        true
    }

    /// Empty the prompt. What was last deleted can still be put back.
    pub fn clear(&mut self) {
        *self = Draft {
            killed: std::mem::take(&mut self.killed),
            ..Draft::default()
        };
    }
}

#[cfg(test)]
mod tests;
