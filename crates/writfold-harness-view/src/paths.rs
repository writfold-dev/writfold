//! The files under `@` in the prompt (#1043, the paths RFC): which word the
//! list is for, the rows for its letters, and when a word is a path.
//!
//! A path is a value only this module makes: a row the operator took
//! ([`Picked::taken`]) or a name typed in full ([`Picked::typed`]). What is
//! made here is then judged as a call by the proved kernels, so this is
//! tested and not proved.
use crate::words::{
    Trigger,
    rank::{Source, rank_fields},
    spans,
};
use std::collections::BTreeSet;

mod files;
pub use files::{Files, Found};

/// The most paths one prompt carries: the calls of one model step.
pub const MOST: usize = 8;

/// The word at the cursor that begins with `@`: where its `@` is, and the
/// letters after it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Word {
    pub at: usize,
    pub letters: String,
}

impl Word {
    /// The byte after the word's last letter.
    pub fn end(&self) -> usize {
        self.at.saturating_add(1).saturating_add(self.letters.len())
    }
}

/// The `@` word at `cursor`, delegated directly to [`crate::words::spans`]
/// (one tokenizer for both `/` and `@`, #1686).
pub fn word_at(text: &str, cursor: usize, folds: &[(usize, usize)]) -> Option<Word> {
    let span = spans(text.as_bytes(), folds)
        .into_iter()
        .find(|span| span.trigger == Trigger::At && span.at < cursor && cursor <= span.end)?;
    let letters = text.get(span.at.saturating_add(1)..span.end)?.to_owned();
    Some(Word {
        at: span.at,
        letters,
    })
}

/// A file or folder the operator named; a folder's ends with `/`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Picked(String);

/// What the editor knows of a word when it ends.
#[derive(Clone, Copy, Debug)]
pub struct Typed<'a> {
    /// Every letter of the word came from a key.
    pub by_keys: bool,
    /// Esc did not close the list on it.
    pub open: bool,
    pub letters: &'a str,
    /// The files its letters name ([`named`]).
    pub names: &'a [String],
}

impl Picked {
    /// The operator took a row.
    pub fn taken(row: &str) -> Self {
        Picked(row.to_owned())
    }

    /// The name was typed out in full: by keys, with the list open, inside
    /// the work tree, and it names exactly one file.
    pub fn typed(facts: Typed<'_>) -> Option<Self> {
        match facts.names {
            [one] if facts.by_keys && facts.open && inside(facts.letters) => {
                Some(Picked(one.clone()))
            }
            _ => None,
        }
    }

    pub fn path(&self) -> &str {
        &self.0
    }
}

/// The best files for `letters`, and how many match in all: all seven classes
/// (`Exact` ..= `PathOrder`) via [`rank_fields`] with [`Source::Files`] (#1686).
pub fn matching<'a>(
    files: impl Iterator<Item = &'a String>,
    letters: &str,
) -> (Vec<String>, usize) {
    // The files' own order, which a bare `@` shows: the shorter path first.
    let items = files.map(|path| ([path.as_str()], (path.len(), path.as_str()), path));
    let (rows, all) = rank_fields(items, letters, Source::Files);
    (rows.into_iter().cloned().collect(), all)
}

/// Whether `letters` could name something inside the work tree.
pub fn inside(letters: &str) -> bool {
    !letters.is_empty()
        && !letters.starts_with(['/', '~'])
        && !letters.split('/').any(|part| part == "..")
}

/// The files and folders `letters` name: the one at that path, else (with
/// no `/`) every one of that name. A folder's path ends with `/`.
pub fn named(entries: &BTreeSet<String>, letters: &str) -> Vec<String> {
    let folder = format!("{letters}/");
    if let Some(path) = entries.get(letters).or_else(|| entries.get(&folder)) {
        return vec![path.clone()];
    }
    if letters.contains('/') {
        return Vec::new();
    }
    (entries.iter())
        .filter(|path| {
            let name = path.strip_suffix('/').unwrap_or(path);
            name.rsplit('/').next() == Some(letters)
        })
        .take(2)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests;
