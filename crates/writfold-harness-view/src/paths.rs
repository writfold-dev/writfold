//! The files under `@` in the prompt (#1043, the paths RFC): which word the
//! list is for, the rows for its letters, and when a word is a path.
//!
//! A path is a value only this module makes: a row the operator took
//! ([`Picked::taken`]) or a name typed in full ([`Picked::typed`]). What is
//! made here is then judged as a call by the proved kernels, so this is
//! tested and not proved.
use crate::{
    layout::{self, Room},
    line::{Line, Tone},
    list::{self, Around, List, Row},
};
use std::collections::BTreeSet;

/// The most paths one prompt carries: the calls of one model step.
pub const MOST: usize = 8;

/// The most rows kept for one word; the header says when there are more.
const KEPT: usize = 200;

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

/// The `@` word the cursor stands in or at the end of. An `@` begins one at
/// the start of the prompt, or after a space, a quote or an opening bracket.
pub fn word(text: &str, cursor: usize) -> Option<Word> {
    let before = text.get(..cursor)?;
    let begin = before
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(at, c)| at.saturating_add(c.len_utf8()));
    let held = before.get(begin..)?;
    let at = held.char_indices().rev().find_map(|(at, c)| {
        let opens = held
            .get(..at)
            .and_then(|head| head.chars().next_back())
            .is_none_or(|c| matches!(c, '"' | '\'' | '`' | '(' | '[' | '{'));
        (c == '@' && opens).then_some(begin.saturating_add(at))
    })?;
    let rest = text.get(at.saturating_add(1)..)?;
    let letters = rest.split(char::is_whitespace).next().unwrap_or_default();
    Some(Word {
        at,
        letters: letters.to_owned(),
    })
}

/// A path the operator named.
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

/// Whether `letters` could name something inside the work tree.
pub fn inside(letters: &str) -> bool {
    !letters.is_empty()
        && !letters.starts_with(['/', '~'])
        && !letters.split('/').any(|part| part == "..")
}

/// The files `letters` name: the one at that path, else (with no `/`) every
/// file of that name.
pub fn named(files: &BTreeSet<String>, letters: &str) -> Vec<String> {
    if files.contains(letters) {
        return vec![letters.to_owned()];
    }
    if letters.contains('/') {
        return Vec::new();
    }
    (files.iter())
        .filter(|path| path.rsplit('/').next() == Some(letters))
        .take(2)
        .cloned()
        .collect()
}

/// The files whose path holds `letters` as one run, whatever the case:
/// those that hold it in the file's name first, then in path order; and how
/// many there are in all.
pub fn matching<'a>(
    files: impl Iterator<Item = &'a String>,
    letters: &str,
) -> (Vec<String>, usize) {
    let wanted = letters.to_lowercase();
    let mut found: Vec<(bool, &String)> = files
        .filter_map(|path| {
            let lower = path.to_lowercase();
            let name = lower.rsplit('/').next().unwrap_or_default();
            (lower.contains(&wanted)).then(|| (!name.contains(&wanted), path))
        })
        .collect();
    let all = found.len();
    found.sort();
    let rows = found.into_iter().take(KEPT).map(|(_, path)| path.clone());
    (rows.collect(), all)
}

/// The rows for one word, as the names thread found them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Found {
    pub letters: String,
    pub paths: Vec<String>,
    /// How many files match; more than the rows kept of a large tree.
    pub all: usize,
    /// The walk has not ended: more may come.
    pub listing: bool,
}

/// The list on the loop's side: the word, the last rows for it and the focus.
#[derive(Debug, Default)]
pub struct Files {
    word: Option<Word>,
    found: Found,
    list: List,
}

impl Files {
    /// The word as it now stands. True when rows have to be asked for.
    pub fn now(&mut self, word: Option<Word>) -> bool {
        let letters = |word: &Option<Word>| word.as_ref().map(|word| word.letters.clone());
        let ask = word.is_some() && letters(&word) != letters(&self.word);
        if word.as_ref().map(|word| word.at) != self.word.as_ref().map(|word| word.at) {
            self.list = List::default();
            self.found = Found::default();
        }
        self.word = word;
        ask
    }

    /// Rows arrived. Those for letters that have changed since are dropped.
    pub fn found(&mut self, found: Found) {
        if (self.word.as_ref()).is_some_and(|word| word.letters == found.letters) {
            self.found = found;
        }
    }

    pub fn open(&self) -> bool {
        self.word.is_some()
    }

    /// The rows are those of the word as it stands.
    pub fn ready(&self) -> bool {
        (self.word.as_ref()).is_some_and(|word| word.letters == self.found.letters)
    }

    fn rows(&self) -> Vec<Row> {
        (self.found.paths.iter())
            .map(|path| Row {
                id: path.clone(),
                label: path.clone(),
                ..Row::default()
            })
            .collect()
    }

    /// The path of the row in focus.
    pub fn focused(&self) -> Option<String> {
        let rows = self.rows();
        let at = self.list.at(&rows)?;
        rows.get(at).map(|row| row.id.clone())
    }

    /// Move the focus.
    pub fn key(&mut self, key: list::Key) {
        let rows = self.rows();
        self.list.key(key, &rows);
    }

    pub fn lines(&self, room: Room) -> Vec<Line> {
        let Some(word) = &self.word else {
            return Vec::new();
        };
        let rows = self.rows();
        let mut header = String::from("files · enter picks · esc closes");
        if self.found.listing {
            header.push_str(" · listing…");
        }
        let around = Around {
            header: Some(&header),
            more: "type to filter",
        };
        let mut out = self.list.lines(&rows, around, room);
        if rows.is_empty() && self.ready() && !self.found.listing {
            let none = format!("  no file holds `{}` · enter sends", word.letters);
            out.push(layout::fit_line(Line::new(Tone::Dim, none), room));
        }
        out
    }
}

#[cfg(test)]
mod tests;
