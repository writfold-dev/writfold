//! The keys of a shell's line editor (#917), as the table in the final
//! design ("The prompt editor's keys"). A line is a line the operator
//! wrote, not a row the terminal wrapped. A word is a run of letters,
//! digits and `_`; `Ctrl+W` goes to the last blank, so it takes a whole
//! path. Every step is by grapheme.
use super::{Block, Blocks, Draft, Picked};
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
    /// The pastes that were whole in it.
    blocks: Vec<Block>,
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
        let seen = self.seen();
        let before = seen.get(..from).unwrap_or_default();
        (before.grapheme_indices(true).rev())
            .take_while(|(_, grapheme)| of(grapheme))
            .last()
            .map_or(from, |(at, _)| at)
    }

    /// Forward from `from` over the graphemes that are `of` a kind.
    fn forward_over(&self, from: usize, of: impl Fn(&str) -> bool) -> usize {
        let seen = self.seen();
        let after = seen.get(from..).unwrap_or_default();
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
        let seen = self.seen();
        let before = seen.get(..self.cursor).unwrap_or_default();
        (before.rfind('\n')).map_or(0, |at| at.saturating_add(1))
    }

    fn line_end(&self) -> usize {
        let seen = self.seen();
        let after = seen.get(self.cursor..).unwrap_or_default();
        self.cursor
            .saturating_add(after.find('\n').unwrap_or(after.len()))
    }

    /// Delete `from..to` and keep it, to be put back; a folded paste it
    /// reaches into goes whole.
    fn kill(&mut self, from: usize, to: usize) {
        let (from, to) = self.blocks.widen((from, to));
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
        let blocks: Vec<Block> = (self.blocks.list.iter())
            .filter(|block| block.from >= from && block.to <= to)
            .map(|&block| Block {
                from: block.from.saturating_sub(from),
                to: block.to.saturating_sub(from),
                ..block
            })
            .collect();
        let folded = |block: &&Block| block.folded;
        self.removed = blocks.iter().find(folded).map(|block: &Block| block.number);
        self.killed = Killed {
            text: text.to_owned(),
            marks,
            blocks,
        };
        let at = self.replace(from, to, "");
        self.set_cursor(at);
    }

    /// Put back what was last deleted. It opens no file list, and a path
    /// that was whole in it is picked again.
    fn put_back(&mut self) -> bool {
        self.blocks.leave(&mut self.cursor);
        let (at, text) = (self.cursor, self.killed.text.clone());
        if !self.put(&text, true) {
            return false;
        }
        for (a, b, path) in self.killed.marks.clone() {
            self.mark(at.saturating_add(a), at.saturating_add(b), path);
        }
        // Put back into an unfolded paste it is that one's text: two blocks
        // never lie one in the other.
        let within = self.blocks.inside(at);
        let restored = self.killed.blocks.iter().filter(|_| !within).copied();
        for mut block in restored.collect::<Vec<_>>() {
            (block.from, block.to) = (at.saturating_add(block.from), at.saturating_add(block.to));
            // Put back twice, the second is another paste.
            if block.number == 0 || self.blocks.list.iter().any(|b| b.number == block.number) {
                block.number = self.blocks.number();
            }
            block.folded = true;
            self.blocks.add(block);
        }
        self.unglue();
        true
    }

    /// A new line. After a `\` typed to ask for one, the `\` goes.
    fn newline(&mut self, continued: bool) -> bool {
        self.blocks.leave(&mut self.cursor);
        if continued && self.continues() {
            let at = self.replace(self.cursor.saturating_sub(1), self.cursor, "");
            self.set_cursor(at);
        }
        self.put("\n", false)
    }

    /// Whether Enter here is a new line: a `\` stands before the cursor.
    pub fn continues(&self) -> bool {
        let at = self.blocks.held(self.cursor).map_or(self.cursor, |b| b.to);
        self.seen().get(..at).unwrap_or_default().ends_with('\\')
    }

    /// Enter, when the prompt is not sent by it.
    pub(super) fn enter(&mut self, key: KeyEvent) -> bool {
        self.newline(
            !key.modifiers
                .intersects(KeyModifiers::ALT | KeyModifiers::SHIFT),
        )
    }

    /// Do what a key of the table does; false when the text is full.
    pub(super) fn apply(&mut self, edit: Edit) -> bool {
        match edit {
            Edit::PutBack => return self.put_back(),
            Edit::Newline => return self.newline(false),
            Edit::Delete => self.delete(),
            Edit::KillBlank
            | Edit::KillWordBack
            | Edit::KillWordForward
            | Edit::KillLineStart
            | Edit::KillLineEnd => self.killing(edit),
            Edit::TextStart
            | Edit::TextEnd
            | Edit::LineStart
            | Edit::LineEnd
            | Edit::Back
            | Edit::Forward
            | Edit::WordBack
            | Edit::WordForward => self.moving(edit),
        }
        true
    }

    /// A move. From a paste the cursor is on it starts at the edge the move
    /// leaves by; where it would end inside one it ends on it.
    fn moving(&mut self, edit: Edit) {
        if let Some(block) = self.blocks.held(self.cursor) {
            self.blocks.on = false;
            match edit {
                Edit::Back => return,
                Edit::Forward => return self.set_cursor(block.to),
                Edit::LineEnd | Edit::WordForward => self.set_cursor(block.to),
                _ => {}
            }
        }
        let to = match edit {
            Edit::TextStart => 0,
            Edit::TextEnd => self.text.len(),
            Edit::LineStart => self.line_start(),
            Edit::LineEnd => self.line_end(),
            Edit::Back => self.previous(),
            Edit::Forward => self.next(),
            Edit::WordBack => self.word_back(),
            Edit::WordForward => self.word_forward(),
            _ => self.cursor,
        };
        self.blocks.go(to, &mut self.cursor);
    }

    /// A key that deletes more than a character. On a paste its reach is
    /// from the edge that takes the paste with it.
    fn killing(&mut self, edit: Edit) {
        if let Some(block) = self.blocks.held(self.cursor) {
            self.blocks.on = false;
            if !matches!(edit, Edit::KillWordForward | Edit::KillLineEnd) {
                self.set_cursor(block.to);
            }
        }
        let cursor = self.cursor;
        let (from, to) = match edit {
            Edit::KillBlank => {
                let end = self.back_over(cursor, blank);
                (self.back_over(end, |g| !blank(g)), cursor)
            }
            Edit::KillWordBack => (self.word_back(), cursor),
            Edit::KillWordForward => (cursor, self.word_forward()),
            Edit::KillLineStart => (self.line_start(), cursor),
            _ => (cursor, self.line_end()),
        };
        self.kill(from, to);
    }

    /// Backspace: on a paste it removes it; right after one it only goes
    /// onto it.
    pub(super) fn backspace(&mut self) {
        if let Some(block) = self.blocks.held(self.cursor) {
            return self.kill(block.from, block.to);
        }
        if let Some(block) = self.blocks.ending(self.cursor) {
            return self.blocks.take_up(block.from, &mut self.cursor);
        }
        let start = self.replace(self.previous(), self.cursor, "");
        self.set_cursor(start);
    }

    /// Delete, the same from the other side.
    fn delete(&mut self) {
        if let Some(block) = self.blocks.held(self.cursor) {
            return self.kill(block.from, block.to);
        }
        if let Some(block) = self.blocks.starting(self.cursor) {
            return self.blocks.take_up(block.from, &mut self.cursor);
        }
        let next = self.next();
        let at = self.replace(self.cursor, next, "");
        self.set_cursor(at);
    }

    /// Empty the prompt. What was last deleted can still be put back.
    pub fn clear(&mut self) {
        let mut killed = std::mem::take(&mut self.killed);
        // A number that goes with this text, sent or not, is spent: put back
        // later, that paste is a new one (#1511).
        for block in &mut killed.blocks {
            if self.blocks.list.iter().any(|b| b.number == block.number) {
                block.number = 0;
            }
        }
        *self = Draft {
            killed,
            blocks: Blocks {
                given: self.blocks.given,
                ..Blocks::default()
            },
            ..Draft::default()
        };
    }
}

#[cfg(test)]
mod tests;
