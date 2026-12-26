//! The list of skills under a `/` in the prompt: the input thread moves it,
//! the loop draws it.
use super::{
    Known, Span,
    rank::{Class, rank},
};
use crate::{
    cells::{Room, fit_line},
    declared::{self, Declared},
    line::{Line, Tone},
    list::{self, Around, List, Row},
    slash,
};
use std::collections::BTreeSet;

/// The most commands named under the skills.
const COMMANDS: usize = 3;

/// The list for one word, and the row in focus.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Listing {
    pub span: Span,
    pub letters: String,
    /// The word is the draft's first, where commands stand.
    first: bool,
    list: List,
}

impl Listing {
    /// The list for `word`; none when nothing has its letters. `was` is the
    /// list as it stood: the focus stays while the word grows.
    pub fn open(
        (span, first): (Span, bool),
        letters: &str,
        was: Option<Self>,
        known: &Known,
    ) -> Option<Self> {
        let list = was.filter(|was| was.span.at == span.at);
        let list = Listing {
            span,
            letters: letters.to_owned(),
            first,
            list: list.map(|was| was.list).unwrap_or_default(),
        };
        let some = !list.rows(&known.declared, &BTreeSet::new()).is_empty();
        (some || !list.commands().is_empty()).then_some(list)
    }

    /// The skills that hold the word's letters as one run, the best first.
    /// Letters that only stand in order do not count: `see /tmp` and Enter
    /// sends the prompt.
    fn rows(&self, declared: &Declared, loaded: &BTreeSet<String>) -> Vec<Row> {
        let skills = (declared.skills.iter()).map(|def| (def.id.as_str(), def.id.as_str(), def));
        let (found, _) = rank(skills, &self.letters, Class::Exact..=Class::PathRun);
        (found.into_iter())
            .map(|def| Row {
                id: def.id.clone(),
                ..declared::row("", def, loaded.contains(&def.id))
            })
            .collect()
    }

    /// The commands that begin with the word, which do nothing here.
    fn commands(&self) -> Vec<&'static str> {
        let word = format!("/{}", self.letters);
        let none = self.first || self.letters.is_empty();
        slash::names()
            .filter(|name| !none && name.starts_with(&word))
            .take(COMMANDS)
            .collect()
    }

    /// Whether a skill is listed, and not only commands.
    pub fn lists(&self, declared: &Declared) -> bool {
        !self.rows(declared, &BTreeSet::new()).is_empty()
    }

    /// The skill in focus, when it can be loaded.
    pub fn focused(&self, known: &Known) -> Option<String> {
        let rows = self.rows(&known.declared, &BTreeSet::new());
        let row = rows.get(self.list.at(&rows)?)?;
        row.off.is_none().then(|| row.id.clone())
    }

    /// Move the focus.
    pub fn key(&mut self, key: list::Key, known: &Known) {
        let rows = self.rows(&known.declared, &BTreeSet::new());
        self.list.key(key, &rows);
    }

    pub fn lines(&self, declared: &Declared, loaded: &BTreeSet<String>, room: Room) -> Vec<Line> {
        let rows = self.rows(declared, loaded);
        let around = Around {
            header: (!rows.is_empty()).then_some("skills · enter picks · esc closes"),
            more: "type to filter",
        };
        let mut out = self.list.lines(&rows, around, room);
        let dim = |name| Line::new(Tone::Dim, format!("  {name}  at the start of a prompt"));
        out.extend((self.commands().into_iter()).map(|name| fit_line(dim(name), room)));
        out
    }
}
