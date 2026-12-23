//! Where the draft's paths and pasted text are (#1043): every edit moves
//! them, and an edit inside a path makes it text again.
use super::{Draft, Picked, Word, paths};

/// A place after `start..end` became `len` bytes; none when the edit took
/// all of it.
fn moved(at: (usize, usize), (start, end, len): (usize, usize, usize)) -> Option<(usize, usize)> {
    let shift = |byte: usize| {
        byte.saturating_sub(end.saturating_sub(start))
            .saturating_add(len)
    };
    let from = match at.0 {
        byte if byte < start => byte,
        byte if byte >= end => shift(byte),
        _ => start,
    };
    let to = match at.1 {
        byte if byte <= start => byte,
        byte if byte >= end => shift(byte),
        _ => start,
    };
    (from < to).then_some((from, to))
}

impl Draft {
    pub(super) fn replace(&mut self, start: usize, end: usize, with: &str) {
        self.text.replace_range(start..end, with);
        let edit = (start, end, with.len());
        self.pasted = (self.pasted.iter())
            .filter_map(|&at| moved(at, edit))
            .collect();
        // An edit that reaches into a path, or runs on from its end, makes
        // the word text.
        self.marks.retain_mut(|(from, to, _)| {
            let inside = start < *to && end > *from || start == end && start > *from && start < *to;
            let Some(at) = moved((*from, *to), edit).filter(|_| !inside) else {
                return false;
            };
            (*from, *to) = at;
            true
        });
        self.unglue();
        self.closed = (self.closed)
            .and_then(|at| moved((at, at.saturating_add(1)), edit))
            .map(|(at, _)| at);
    }

    /// A path with something else run on to it is no longer one.
    pub(super) fn unglue(&mut self) {
        let text = &self.text;
        self.marks.retain(|(from, to, _)| {
            let before = text.get(..*from).and_then(|head| head.chars().next_back());
            let after = text.get(*to..).and_then(|rest| rest.chars().next());
            before.is_none_or(|c| c.is_whitespace() || "\"'`([{".contains(c))
                && after.is_none_or(char::is_whitespace)
        });
    }

    /// The word the file list is for: an `@` word a key was typed in, that
    /// is not a path already and that Esc did not close.
    pub fn word(&self) -> Option<Word> {
        let word = paths::word(&self.text, self.cursor)?;
        let listed = self.closed != Some(word.at)
            && !self.marks.iter().any(|(from, _, _)| *from == word.at)
            && !self.all_pasted(&word);
        listed.then_some(word)
    }

    fn all_pasted(&self, word: &Word) -> bool {
        (word.at..word.end())
            .all(|byte| (self.pasted.iter()).any(|&(from, to)| from <= byte && byte < to))
    }

    /// Whether every letter of `word` came from a key.
    pub fn by_keys(&self, word: &Word) -> bool {
        !(self.pasted.iter()).any(|&(from, to)| from < word.end() && to > word.at)
    }

    /// Whether `word` still stands where it was, unchanged.
    pub fn stands(&self, word: &Word) -> bool {
        paths::word(&self.text, word.end()).is_some_and(|now| now == *word)
    }

    /// Esc closed the list on `word`: it is text.
    pub fn close(&mut self, word: &Word) {
        self.closed = Some(word.at);
    }

    /// Whether Esc closed the list on `word`.
    pub fn closed(&self, word: &Word) -> bool {
        self.closed == Some(word.at)
    }

    /// Put a taken row's path where `word` stands, and a space after it.
    pub fn take(&mut self, word: &Word, picked: Picked) {
        let with = format!("@{}", picked.path());
        let to = word.at.saturating_add(with.len());
        self.replace(word.at, word.end(), &with);
        if !(self.text.get(to..)).is_some_and(|rest| rest.starts_with(char::is_whitespace)) {
            self.replace(to, to, " ");
        }
        self.cursor = to.saturating_add(1);
        self.mark(word.at, to, picked);
    }

    /// Tab on a folder's row: its path stands where `word` stood, as typed
    /// text, and the list stays open on it.
    pub fn go_into(&mut self, word: &Word, folder: &str) {
        let with = format!("@{folder}");
        self.replace(word.at, word.end(), &with);
        self.cursor = word.at.saturating_add(with.len());
    }

    /// The word typed in full at `word` is a path: its text stays.
    pub fn typed(&mut self, word: &Word, picked: Picked) {
        self.mark(word.at, word.end(), picked);
    }

    pub(super) fn mark(&mut self, from: usize, to: usize, picked: Picked) {
        self.marks.retain(|(at, _, _)| *at != from);
        if self.marks.len() < paths::MOST {
            self.marks.push((from, to, picked));
            self.marks.sort_by_key(|(at, _, _)| *at);
        }
    }

    /// Whether no more paths fit in this prompt.
    pub fn full(&self) -> bool {
        self.marks.len() >= paths::MOST
    }

    /// Where the text names its paths, as byte ranges.
    pub fn places(&self) -> Vec<(usize, usize)> {
        (self.marks.iter()).map(|&(a, b, _)| (a, b)).collect()
    }

    /// The prompt's paths, in order.
    pub fn paths(&self) -> Vec<String> {
        (self.marks.iter())
            .map(|(_, _, picked)| picked.path().to_owned())
            .collect()
    }
}
