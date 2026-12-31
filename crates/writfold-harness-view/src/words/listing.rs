//! The list of skills under a `/` in the prompt: the input thread moves it,
//! the loop draws it.
use super::{
    Known, Span,
    rank::{self, Source},
};
use crate::{
    cells::{Room, fit_line},
    declared::{self, Declared},
    line::{Line, Tone},
    list::{self, Around, List, Pick, Row},
    slash,
};
use std::collections::BTreeSet;

/// The most commands named under the skills.
const COMMANDS: usize = 3;

/// The list for one word, and the row in focus.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Listing {
    pub span: Span,
    pub letters: String,
    /// The word is the draft's first, where commands stand.
    first: bool,
    list: List,
}

impl Listing {
    /// The list for `word`; none when nothing has its letters. `was` is the
    /// list as it stood: a row moved to is forgotten with other letters.
    pub fn open(
        (span, first): (Span, bool),
        letters: &str,
        was: Option<Self>,
        known: &Known,
    ) -> Option<Self> {
        let list = was.filter(|was| was.span.at == span.at && was.letters == letters);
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
        let skills = (declared.skills.iter().enumerate()).map(|(order, def)| {
            let tie = if self.letters.is_empty() {
                (None, order)
            } else {
                (Some(def.id.as_str()), order)
            };
            ([def.id.as_str()], tie, def)
        });
        let (found, _) = rank::rank_fields(skills, &self.letters, Source::Skills);
        (found.into_iter())
            .map(|def| {
                let is_loaded = loaded.contains(&def.id);
                let label = if is_loaded {
                    format!("/{} · loaded", def.id)
                } else {
                    format!("/{}", def.id)
                };
                Row {
                    id: def.id.clone(),
                    label,
                    marks: rank::shifted_marks(&def.id, &self.letters, 1),
                    ..declared::row("", def, is_loaded)
                }
            })
            .collect()
    }

    /// The commands that match the word, which do nothing here.
    fn commands(&self) -> Vec<&'static str> {
        if self.first || self.letters.is_empty() {
            return Vec::new();
        }
        let items = (slash::names().enumerate()).map(|(order, name)| {
            let word = name.strip_prefix('/').unwrap_or(name);
            ([word], order, name)
        });
        let (found, _) = rank::rank_fields(items, &self.letters, Source::Commands);
        found.into_iter().take(COMMANDS).collect()
    }

    /// Whether a skill is listed, and not only commands.
    pub fn lists(&self, declared: &Declared) -> bool {
        !self.rows(declared, &BTreeSet::new()).is_empty()
    }

    /// The skill in focus, or why it cannot be loaded.
    pub fn pick(&self, known: &Known) -> Option<Pick> {
        let rows = self.rows(&known.declared, &BTreeSet::new());
        self.list.pick(&rows)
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
