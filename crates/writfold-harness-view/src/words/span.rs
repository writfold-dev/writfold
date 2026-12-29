//! The one tokenizer of the words a list stands under (#1669): `/` and `@`.
//! Over bytes and whole numbers, with plain loops: no text type, closure or
//! iterator, so that it can move to a proved crate as it is.

/// What begins a word.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Trigger {
    /// `/`: a skill, or a command at the start.
    Slash,
    /// `@`: a file.
    At,
}

/// A word: its opener's byte, and the byte after its last letter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    pub trigger: Trigger,
    pub at: usize,
    pub end: usize,
}

impl Span {
    pub fn range(self) -> (usize, usize) {
        (self.at, self.end)
    }
}

fn byte(text: &[u8], at: usize) -> u8 {
    match text.get(at) {
        Some(byte) => *byte,
        None => 0,
    }
}

/// The bytes of the blank character at `at`; 0 when it is none.
pub fn blank(text: &[u8], at: usize) -> usize {
    let (next, last) = (
        byte(text, at.saturating_add(1)),
        byte(text, at.saturating_add(2)),
    );
    match (byte(text, at), next, last) {
        (b'\t'..=b'\r' | b' ', _, _) => 1,
        (0xc2, 0x85 | 0xa0, _) => 2,
        (0xe1, 0x9a, 0x80)
        | (0xe2, 0x80, 0x80..=0x8a | 0xa8 | 0xa9 | 0xaf)
        | (0xe2, 0x81, 0x9f)
        | (0xe3, 0x80, 0x80) => 3,
        _ => 0,
    }
}

/// Whether a word may begin straight after `byte`: a quote or an opening
/// bracket.
fn opener(byte: u8) -> bool {
    matches!(byte, b'"' | b'\'' | b'`' | b'(' | b'[' | b'{')
}

/// Whether a `/` word may hold `byte`.
fn letter(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':') || byte >= 0x80
}

/// The first byte of `text` from `from` on that is not the word's, before
/// `stop`.
fn end(text: &[u8], trigger: Trigger, from: usize, stop: usize) -> usize {
    let mut at = from;
    let mut before = 0;
    while at < stop {
        let now = byte(text, at);
        let ends = match trigger {
            Trigger::Slash => !letter(now),
            Trigger::At => now == b'@' && opener(before),
        };
        if ends || blank(text, at) > 0 {
            return at;
        }
        before = now;
        at = at.saturating_add(1);
    }
    at
}

/// The words of `text`, from left to right and apart. One begins at the
/// start, after a blank, a quote, an opening bracket or a fold; it ends at
/// the first byte it may not hold, or where a fold begins. `folds` are the
/// folded pastes, in order and apart: nothing in them is a word.
pub fn spans(text: &[u8], folds: &[(usize, usize)]) -> Vec<Span> {
    spans_with(text, folds, &[])
}

/// [`spans`], with `taken` pick ranges: inside a pick `(at, to)`, every byte
/// after the opener counts as part of the word (including blanks, e.g. a
/// picked path with spaces), and scanning resumes at `to` so typing straight
/// after a pick extends the word beyond the pick (#1686).
pub fn spans_with(text: &[u8], folds: &[(usize, usize)], taken: &[(usize, usize)]) -> Vec<Span> {
    let mut found = Vec::new();
    let (mut at, mut fold, mut opens) = (0, 0, true);
    while at < text.len() {
        let (from, to) = match folds.get(fold) {
            Some(range) => *range,
            None => (text.len(), text.len()),
        };
        if at >= from {
            fold = fold.saturating_add(1);
            at = at.max(to);
            opens = true;
            continue;
        }
        let wide = blank(text, at);
        let now = byte(text, at);
        let trigger = match now {
            b'/' => Some(Trigger::Slash),
            b'@' => Some(Trigger::At),
            _ => None,
        };
        match trigger {
            Some(trigger) if opens => {
                let stop = from.min(text.len());
                let held = held_end(taken, at, stop);
                let scan_from = held.max(at.saturating_add(1));
                let end = end(text, trigger, scan_from, stop);
                found.push(Span { trigger, at, end });
                at = end;
                opens = opener(byte(text, at.saturating_sub(1)));
            }
            _ => {
                opens = wide > 0 || opener(now);
                at = at.saturating_add(wide.max(1));
            }
        }
    }
    found
}

/// If a pick in `taken` begins at `at` and fits within `stop`, its end byte;
/// otherwise `0`.
fn held_end(taken: &[(usize, usize)], at: usize, stop: usize) -> usize {
    let mut index = 0;
    while let Some(&(from, to)) = taken.get(index) {
        if from == at && to > at && to <= stop {
            return to;
        }
        index = index.saturating_add(1);
    }
    0
}

/// Whether `ranges` and the bytes `at` share one.
pub fn touches(ranges: &[(usize, usize)], at: (usize, usize)) -> bool {
    let mut index = 0;
    while let Some(&(from, to)) = ranges.get(index) {
        if from < at.1 && to > at.0 {
            return true;
        }
        index = index.saturating_add(1);
    }
    false
}

/// Whether every byte of `at` is in one of `ranges`.
pub fn covered(ranges: &[(usize, usize)], at: (usize, usize)) -> bool {
    let mut byte = at.0;
    while byte < at.1 {
        if !touches(ranges, (byte, byte.saturating_add(1))) {
            return false;
        }
        byte = byte.saturating_add(1);
    }
    true
}

#[cfg(test)]
mod tests;
