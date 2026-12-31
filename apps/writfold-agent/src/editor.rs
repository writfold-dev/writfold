pub use blocks::{Block, Blocks, Folded, Pastes};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::borrow::Cow;
use unicode_segmentation::UnicodeSegmentation;
use writfold_harness_view::{
    inert::{self, Unseen},
    paths::{self, Picked, Word},
};

// For words of the program's own making that go to the terminal as they are
// (an error before a session). Nothing the operator wrote goes through here:
// a draft keeps what it was given and is only drawn safe (#1461).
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

/// Why a paste did not go in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refused {
    /// The draft would pass [`MOST`].
    TooLarge,
    /// It holds a NUL: it is not text.
    NotText,
}

/// What a paste that went in was.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Pasted {
    pub unseen: Unseen,
    /// The lines and characters of the block it folded to.
    pub folded: Option<(usize, usize)>,
}

/// The most bytes one draft holds: about 64,000 tokens, a quarter of a
/// large context. A paste past it is refused whole and said so.
pub const MOST: usize = 256 * 1024;

#[derive(Default)]
pub struct Draft {
    /// The first word of a prompt that was brought back.
    prompt: Option<String>,
    text: String,
    cursor: usize,
    /// The bytes no key typed: pasted, recalled or put there (#1043).
    pasted: Vec<(usize, usize)>,
    /// The words that are paths, each with its place.
    marks: Vec<(usize, usize, Picked)>,
    /// What the last deletion took (#917).
    killed: keys::Killed,
    /// The pastes that folded, and where the cursor stands to them (#1464).
    blocks: Blocks,
    /// The number of a folded paste a key has just deleted.
    removed: Option<usize>,
}

impl Draft {
    pub fn text(&self) -> &str {
        &self.text
    }
    /// What Enter sends, and where it begins in the draft: blank space
    /// (and any leading UTF-8 BOM, #1911) that keys typed around the words
    /// is left off, and nothing a paste brought.
    pub fn sent(&self) -> (&str, usize) {
        let words = self
            .text
            .trim_start_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}');
        let first = self.text.len().saturating_sub(words.len());
        let pasted = self.pasted.iter();
        let start = pasted
            .clone()
            .map(|&(from, _)| from)
            .fold(first, usize::min);
        let last = self.text.trim_end().len();
        let end = pasted.map(|&(_, to)| to).fold(last, usize::max);
        (self.text.get(start..end).unwrap_or_default(), start)
    }

    pub fn before(&self) -> &str {
        self.text.get(..self.cursor).unwrap_or_default()
    }

    /// The text as the keys walk it: a folded paste is one unbroken word of
    /// the same length, so every place in it is a place in the text, and
    /// where a move ends inside one it is put on it. Its ends are a control
    /// character, which no grapheme reaches over: a combining mark typed
    /// after a paste is one of its own, and no key takes a byte of the paste
    /// with it.
    fn seen(&self) -> Cow<'_, str> {
        let mut folded = self.blocks.ranges().peekable();
        if folded.peek().is_none() {
            return Cow::Borrowed(&self.text);
        }
        let mut seen = self.text.clone();
        for (from, to) in folded {
            let width = to.saturating_sub(from);
            let mut word = "x".repeat(width.saturating_sub(2));
            word.insert(0, '\u{1}');
            if width > 1 {
                word.push('\u{1}');
            }
            seen.replace_range(from..to, &word);
        }
        Cow::Owned(seen)
    }

    fn next(&self) -> usize {
        let seen = self.seen();
        seen.grapheme_indices(true)
            .find(|(i, _)| *i > self.cursor)
            .map_or(seen.len(), |(i, _)| i)
    }

    fn previous(&self) -> usize {
        let seen = self.seen();
        seen.get(..self.cursor)
            .unwrap_or_default()
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    /// A paste of the operator's: it goes in exactly, and folds when it is
    /// long, but where it goes into an unfolded one and is part of it.
    pub fn paste(&mut self, input: &str) -> Result<Pasted, Refused> {
        self.blocks.leave(&mut self.cursor);
        let inside = self.blocks.inside(self.cursor);
        let (from, before) = (self.cursor, self.text.len());
        let unseen = self.insert(input)?;
        let to = from.saturating_add(self.text.len().saturating_sub(before));
        let folded = (!inside)
            .then(|| self.text.get(from..to))
            .flatten()
            .and_then(|text| {
                let mut block = Block {
                    from,
                    to,
                    number: 0,
                    folded: true,
                    lines: 0,
                    characters: 0,
                    unseen: false,
                    edited: false,
                    secret: false,
                };
                block.count(text);
                spans::folds(block.lines, block.characters).then_some(block)
            })
            .map(|mut block| {
                block.number = self.blocks.number();
                self.blocks.add(block);
                (block.lines, block.characters)
            });
        Ok(Pasted { unseen, folded })
    }

    /// `tab` on a paste or in an unfolded one; false anywhere else.
    pub fn tab(&mut self) -> bool {
        self.blocks.tab(&mut self.cursor)
    }

    /// `esc` closes the paste the cursor is at; false where there is none.
    pub fn escape(&mut self) -> bool {
        self.blocks.esc(&mut self.cursor)
    }

    /// The folded paste deleted since this was last asked, for the news.
    pub fn take_removed(&mut self) -> Option<usize> {
        self.removed.take()
    }

    /// The folded pastes and where the cursor is to them.
    pub fn pastes(&self) -> Pastes {
        Pastes {
            leads: self.leads_as_prompt(),
            paste_line: self.blocks.cursor_line(&self.text, self.cursor),
            ..self.blocks.shown(self.cursor)
        }
    }

    /// What the draft holds was brought back and had been sent as a prompt:
    /// while it begins with the same word it is one still (#1511).
    pub fn as_prompt(&mut self) {
        let word = self.sent().0.split_whitespace().next();
        self.prompt = word.map(str::to_owned);
    }

    /// Whether what Enter would send is a prompt, never a command: it begins
    /// with a paste, folded or not, or was brought back as one. Blank space
    /// typed before the paste does not count.
    pub fn leads_as_prompt(&self) -> bool {
        let (sent, start) = self.sent();
        let sent = sent.trim_start();
        if (self.prompt.as_deref()).is_some_and(|word| sent.starts_with(word)) {
            return true;
        }
        let blank = |to: usize| {
            let typed = self.text.get(start..to);
            typed.is_some_and(|typed| typed.trim().is_empty())
        };
        (self.blocks.list.iter()).any(|block| blank(block.from))
    }

    /// Put text no key typed at the cursor, as it came but with every line
    /// end one line feed and any leading UTF-8 BOM stripped (#1911): how many
    /// of its characters are not drawn as themselves. Nothing is put when it
    /// is refused.
    pub fn insert(&mut self, input: &str) -> Result<Unseen, Refused> {
        let input = input.trim_start_matches('\u{FEFF}');
        if input.contains('\0') {
            return Err(Refused::NotText);
        }
        let text = input.replace("\r\n", "\n").replace('\r', "\n");
        let unseen = inert::counted(&text);
        match self.put(&text, true) {
            true => Ok(unseen),
            false => Err(Refused::TooLarge),
        }
    }

    /// Put back what a draft, a sent prompt or the history held. All of it
    /// goes back, also where two messages taken back are together more than
    /// a draft takes: nothing is lost, and [`Draft::over`] says so.
    pub fn bring_back(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        self.hold(&text, true);
    }

    /// The bytes of a draft that is more than a prompt holds.
    pub fn over(&self) -> Option<usize> {
        Some(self.text.len()).filter(|&len| len > MOST)
    }

    fn put(&mut self, text: &str, pasted: bool) -> bool {
        if self.text.len().saturating_add(text.len()) > MOST {
            return false;
        }
        // What is typed or pasted into an empty draft is new.
        if self.text.is_empty() {
            self.prompt = None;
        }
        self.hold(text, pasted);
        true
    }

    fn hold(&mut self, text: &str, pasted: bool) {
        // What is typed or put on a paste goes after it.
        self.blocks.leave(&mut self.cursor);
        let start = self.cursor;
        self.replace(start, start, text);
        if pasted && !text.is_empty() {
            self.pasted.push((start, start.saturating_add(text.len())));
        }
        let end = start.saturating_add(text.len());
        // Inserting a joiner can combine the graphemes on both sides.
        let seen = self.seen();
        let next = seen.grapheme_indices(true).find(|(i, _)| *i >= end);
        let to = next.map_or(self.text.len(), |(i, _)| i);
        drop(seen);
        self.set_cursor(to);
    }

    /// Whether the cursor is on the draft's last row (its own lines, not
    /// the terminal's wrapping).
    pub fn on_last_row(&self) -> bool {
        !self
            .seen()
            .get(self.cursor..)
            .unwrap_or_default()
            .contains('\n')
    }

    /// Move the cursor one row up or down, to the same column in cells of
    /// characters; the first row has none above and the last none below.
    pub fn vertical(&mut self, down: bool) {
        // From a paste it is on: from the edge the move leaves by.
        let from = match self.blocks.held(self.cursor) {
            Some(block) if down => block.to,
            _ => self.cursor,
        };
        let seen = self.seen();
        let before = seen.get(..from).unwrap_or_default();
        let row = before.rsplit('\n').next().unwrap_or_default();
        let column: usize = (self.blocks)
            .across(row, from.saturating_sub(row.len()))
            .map(|(_, cells)| cells)
            .sum();
        let row_start = |from: usize| seen.get(..from).and_then(|t| t.rfind('\n'));
        let (start, end) = if down {
            let Some(newline) = seen.get(from..).and_then(|t| t.find('\n')) else {
                return;
            };
            let start = from.saturating_add(newline).saturating_add(1);
            let rest = seen.get(start..).unwrap_or_default();
            (
                start,
                start.saturating_add(rest.find('\n').unwrap_or(rest.len())),
            )
        } else {
            let Some(here) = row_start(from) else {
                return;
            };
            let start = row_start(here).map_or(0, |at| at.saturating_add(1));
            (start, here)
        };
        let row = seen.get(start..end).unwrap_or_default();
        let mut reached = 0_usize;
        // Inside a paste's word is on the paste: a byte into it.
        let at = (self.blocks.across(row, start))
            .find_map(|(at, cells)| {
                let before = reached;
                reached = reached.saturating_add(cells);
                (reached > column).then(|| at.saturating_add(usize::from(column > before)))
            })
            .unwrap_or(row.len());
        drop(seen);
        self.blocks.go(start.saturating_add(at), &mut self.cursor);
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
            KeyCode::Backspace => self.backspace(),
            // The numbers of its pastes are not given again.
            KeyCode::Esc => {
                *self = Self {
                    blocks: Blocks {
                        given: self.blocks.given,
                        ..Blocks::default()
                    },
                    ..Self::default()
                }
            }
            _ => {}
        }
        true
    }
}

mod blocks;
#[cfg(test)]
mod blocks_tests;
mod keys;
#[cfg(test)]
mod pasted_tests;
mod places;
pub mod spans;

/// Export all paste blocks of `draft` (folded or unfolded) shifted by `draft.sent().1` (#1466).
pub fn draft_blocks(draft: &Draft) -> Vec<writfold_harness::event::PasteBlock> {
    let (_, cut) = draft.sent();
    draft.blocks.export(cut)
}

/// Mark the paste block `number` in `draft` as holding a potential secret (#1468).
pub fn mark_paste_secret(draft: &mut Draft, number: usize) {
    draft.blocks.set_secret(number);
}

/// The most recently allocated paste number in `draft`.
pub fn last_paste_number(draft: &Draft) -> Option<usize> {
    (draft.blocks.given > 0).then_some(draft.blocks.given)
}

/// Restore a prompt and its paste blocks (folded) into `draft` (#1466).
pub fn bring_back_with_blocks(
    draft: &mut Draft,
    text: &str,
    blocks: &[writfold_harness::event::PasteBlock],
) {
    draft.clear();
    draft.bring_back(text);
    draft.blocks.restore(&draft.text, blocks);
    if !blocks.is_empty() {
        draft.as_prompt();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_clusters_and_keep_a_rejected_paste_out() {
        let mut draft = Draft::default();
        assert_eq!(draft.insert("é👩‍💻a\u{301}界"), Ok(Unseen::default()));
        for code in [KeyCode::Left, KeyCode::Backspace, KeyCode::Backspace] {
            assert!(draft.key(KeyEvent::new(code, KeyModifiers::NONE)));
        }
        assert_eq!(draft.insert(&"x".repeat(MOST)), Err(Refused::TooLarge));
        assert_eq!(draft.insert("a\0b"), Err(Refused::NotText));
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
