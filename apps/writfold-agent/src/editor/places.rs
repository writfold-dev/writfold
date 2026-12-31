//! Where the draft's paths and pasted text are (#1043): every edit moves
//! them, and an edit inside a path makes it text again.
use super::{Draft, Picked, Word, paths, spans::moved};
use writfold_harness_view::words::{self, Span};

impl Draft {
    /// The one place bytes leave the text: a range that reaches into a
    /// folded paste takes all of it ([`super::spans::widen`]). Where the
    /// change begins.
    pub(super) fn replace(&mut self, start: usize, end: usize, with: &str) -> usize {
        let (start, end) = self.blocks.widen((start, end));
        self.text.replace_range(start..end, with);
        let edit = (start, end, with.len());
        self.blocks.mark_edited(edit);
        self.blocks.moved(edit);
        // An unfolded paste is counted again when the edit reached it; no
        // edit reaches into a folded one, which is large and stays as it was.
        for block in &mut self.blocks.list {
            let reached = !block.folded
                && start <= block.to
                && start.saturating_add(with.len()) >= block.from;
            if let Some(text) = self.text.get(block.from..block.to).filter(|_| reached) {
                block.count(text);
            }
        }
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
        start
    }

    /// The one place a key puts the cursor: a place inside a folded paste
    /// is that paste.
    pub(super) fn set_cursor(&mut self, to: usize) {
        self.blocks.go(to, &mut self.cursor);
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
    /// is not a path already (delegated to `words::spans` via `paths::word_at`;
    /// Esc closure is owned by the list state, not the draft, #1686).
    pub fn word(&self) -> Option<Word> {
        if self.blocks.held(self.cursor).is_some() {
            return None;
        }
        let folds = self.folds();
        let word = paths::word_at(&self.text, self.cursor, &folds)?;
        let listed =
            !self.marks.iter().any(|(from, _, _)| *from == word.at) && !self.all_pasted(&word);
        listed.then_some(word)
    }

    fn all_pasted(&self, word: &Word) -> bool {
        (word.at..word.end())
            .all(|byte| (self.pasted.iter()).any(|&(from, to)| from <= byte && byte < to))
    }

    /// The picked words held by the draft, for [`words::Draft`] (#1686).
    pub fn taken(&self) -> Vec<words::Taken<'_>> {
        (self.marks.iter())
            .map(|(from, to, picked)| words::Taken {
                range: (*from, *to),
                id: picked.path(),
            })
            .collect()
    }

    /// The draft as its acting words (`/` and `@`) are read (#1669, #1686).
    pub fn words<'a>(
        &'a self,
        folds: &'a [(usize, usize)],
        taken: &'a [words::Taken<'a>],
    ) -> words::Draft<'a> {
        words::Draft {
            text: &self.text,
            inert: &self.pasted,
            folds,
            taken,
            prompt: self.leads_as_prompt(),
        }
    }

    pub fn folds(&self) -> Vec<(usize, usize)> {
        self.blocks.ranges().collect()
    }

    /// Put the skill `id` where `span` stands, and a space after it.
    pub fn take_skill(&mut self, span: Span, id: &str) {
        let (at, to) = self.put_word(span.range(), &format!("/{id}"));
        // A key took the row: none of its bytes is a paste's, whatever the
        // word it replaced was made of.
        self.pasted = (self.pasted.iter())
            .flat_map(|&(from, end)| [(from, end.min(at)), (from.max(to), end)])
            .filter(|(from, end)| from < end)
            .collect();
    }

    /// A row of the command list put the skill `id` in the empty draft: it
    /// is named as if it had been typed.
    pub fn begin_skill(&mut self, id: &str) {
        self.put_word((0, 0), &format!("/{id}"));
    }

    /// Whether every letter of `word` came from a key.
    pub fn by_keys(&self, word: &Word) -> bool {
        !(self.pasted.iter()).any(|&(from, to)| from < word.end() && to > word.at)
    }

    /// Whether `word` still stands where it was, unchanged.
    pub fn stands(&self, word: &Word) -> bool {
        let folds = self.folds();
        paths::word_at(&self.text, word.end(), &folds).is_some_and(|now| now == *word)
    }

    /// Put a taken row's path where `word` stands, and a space after it.
    pub fn take(&mut self, word: &Word, picked: Picked) {
        let (at, to) = self.put_word((word.at, word.end()), &format!("@{}", picked.path()));
        self.mark(at, to, picked);
    }

    /// Put `with` where a word stands, and the cursor after the space that
    /// follows it. Where `with` is.
    fn put_word(&mut self, (from, to): (usize, usize), with: &str) -> (usize, usize) {
        let at = self.replace(from, to, with);
        let to = at.saturating_add(with.len());
        // A paste that begins with blank space is not the space after a path.
        let spaced = (self.text.get(to..)).and_then(|rest| rest.chars().next());
        let spaced = spaced.filter(|c| c.is_whitespace() && self.blocks.starting(to).is_none());
        if spaced.is_none() {
            self.replace(to, to, " ");
        }
        self.set_cursor(to.saturating_add(spaced.map_or(1, char::len_utf8)));
        (at, to)
    }

    /// Tab on a folder's row: its path stands where `word` stood, as typed
    /// text, and the list stays open on it.
    pub fn go_into(&mut self, word: &Word, folder: &str) {
        let with = format!("@{folder}");
        let at = self.replace(word.at, word.end(), &with);
        self.set_cursor(at.saturating_add(with.len()));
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
    #[cfg(test)]
    pub fn places(&self) -> Vec<(usize, usize)> {
        (self.marks.iter()).map(|&(a, b, _)| (a, b)).collect()
    }

    /// The prompt's paths, in order.
    #[cfg(test)]
    pub fn paths(&self) -> Vec<String> {
        (self.marks.iter())
            .map(|(_, _, picked)| picked.path().to_owned())
            .collect()
    }
}
