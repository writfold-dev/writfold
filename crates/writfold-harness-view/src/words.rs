//! The words of a draft that a list stands under and that act (#1669):
//! `/skill` anywhere, and a command at the start.
//!
//! [`acts`] is the one decision. What it finds is marked in the prompt, and
//! what it finds when the prompt is sent is loaded, so a word is marked if
//! and only if it acts. It is pure: the draft, the bytes no key typed and
//! the declared skills go in.
use crate::{
    declared::Declared,
    slash::{self, Refused},
};
use std::collections::BTreeSet;

mod focus;
mod listing;
pub use crate::rank;
mod span;
pub use focus::{Enter, Rows, WordKey, enter, focus};
pub use listing::Listing;
pub use span::{Span, Trigger, spans, spans_with};
use span::{blank, covered, touches};

/// A range of bytes: from, to.
type Range = (usize, usize);

/// A picked word held by the editor: its byte range and what was picked
/// (a path for `@`, or a skill ID for `/`). A pick wins over `inert` and
/// keeps blanks inside its range as one word (#1686).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Taken<'a> {
    pub range: Range,
    pub id: &'a str,
}

/// What the session declares, and the skills of it that can be loaded.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Known {
    pub declared: Declared,
    ids: BTreeSet<String>,
}

impl Known {
    pub fn of(declared: Declared) -> Self {
        let ids = (declared.skills.iter())
            .filter(|def| def.off.is_none())
            .map(|def| def.id.clone())
            .collect();
        Known { declared, ids }
    }

    pub fn has(&self, id: &str) -> bool {
        self.ids.contains(id)
    }
}

/// A draft as this looks at it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Draft<'a> {
    pub text: &'a str,
    /// The bytes no key typed: they name nothing (unless a pick covers them).
    pub inert: &'a [Range],
    /// The folded pastes, in order: each is a word of its own.
    pub folds: &'a [Range],
    /// Picked words held by the editor (#1686): each is one word and acts
    /// when a span matches its exact range.
    pub taken: &'a [Taken<'a>],
    /// It is a prompt whatever it begins with.
    pub prompt: bool,
}

/// A word that acts: where it is, and the skill or path it names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Act {
    pub span: Span,
    pub id: String,
}

/// The words of a draft that act when it is sent.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Acts {
    /// The word of the command the line runs.
    pub command: Option<Span>,
    /// The skills that go with the prompt, in its order.
    pub named: Vec<Act>,
    /// The files that go with the prompt, in its order (#1686).
    pub paths: Vec<Act>,
    /// The draft begins with a skill where a command could stand: it is a
    /// prompt.
    pub leads: bool,
}

impl Acts {
    /// Where the words are that act (sorted by byte offset).
    pub fn places(&self) -> Vec<Range> {
        let mut out: Vec<Range> = (self.command.into_iter())
            .chain(self.named.iter().map(|one| one.span))
            .chain(self.paths.iter().map(|one| one.span))
            .map(Span::range)
            .collect();
        out.sort_unstable();
        out
    }

    /// Whether the word at `span` names a skill or file.
    pub fn names(&self, span: Span) -> bool {
        self.named.iter().any(|one| one.span == span)
            || self.paths.iter().any(|one| one.span == span)
    }

    /// The skills to load, each once.
    pub fn ids(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for one in &self.named {
            if !out.contains(&one.id) {
                out.push(one.id.clone());
            }
        }
        out
    }

    /// The file paths to bring in, in draft order.
    pub fn file_paths(&self) -> Vec<String> {
        self.paths.iter().map(|one| one.id.clone()).collect()
    }
}

impl<'a> Draft<'a> {
    /// Where the line begins that Enter would send, and the line.
    fn line(&self) -> (usize, &'a str) {
        let line = self.text.trim_start();
        let start = self.text.len().saturating_sub(line.len());
        (start, line.trim_end())
    }

    /// All words (`/` and `@`) of this draft, honouring folds and picks.
    pub fn all_spans(&self) -> Vec<Span> {
        let mut ranges = [(0_usize, 0_usize); 16];
        if self.taken.len() <= ranges.len() {
            for (slot, taken) in ranges.iter_mut().zip(self.taken) {
                *slot = taken.range;
            }
            spans_with(
                self.text.as_bytes(),
                self.folds,
                ranges.get(..self.taken.len()).unwrap_or(&[]),
            )
        } else {
            let owned: Vec<Range> = self.taken.iter().map(|t| t.range).collect();
            spans_with(self.text.as_bytes(), self.folds, &owned)
        }
    }

    /// The words that begin with `/`.
    fn slashes(&self) -> impl Iterator<Item = Span> {
        self.all_spans()
            .into_iter()
            .filter(|span| span.trigger == Trigger::Slash)
    }

    /// The `@` words that match an editor pick exactly (winning over `inert`).
    fn picked_paths(&self) -> Vec<Act> {
        self.all_spans()
            .into_iter()
            .filter(|span| span.trigger == Trigger::At)
            .filter_map(|span| {
                let picked = self.taken.iter().find(|t| t.range == span.range())?;
                Some(Act {
                    span,
                    id: picked.id.to_owned(),
                })
            })
            .collect()
    }

    /// The letters after the opener.
    pub fn letters(&self, span: Span) -> &'a str {
        let from = span.at.saturating_add(1);
        self.text.get(from..span.end).unwrap_or_default()
    }

    /// Whether what stands at `end` ends a word there: a path goes on.
    fn ends(&self, end: usize) -> bool {
        let next = self.text.as_bytes().get(end);
        next.is_none_or(|next| b",;!?)]}\"'`".contains(next))
            || blank(self.text.as_bytes(), end) > 0
            || self.folds.iter().any(|&(from, _)| from == end)
    }

    /// The skill `span` names: all of its letters, or all but the marks that
    /// end a sentence.
    fn act(&self, span: Span, known: &Known) -> Option<Act> {
        if touches(self.inert, span.range()) || !self.ends(span.end) {
            return None;
        }
        let letters = self.letters(span);
        let id = [letters, letters.trim_end_matches(['.', ':'])]
            .into_iter()
            .find(|id| known.has(id))?;
        let end = span.at.saturating_add(1).saturating_add(id.len());
        Some(Act {
            span: Span { end, ..span },
            id: id.to_owned(),
        })
    }
}

/// Whether the list of commands has the line: one word that a command
/// begins with.
fn commands_have(line: &str) -> bool {
    !line.contains(char::is_whitespace) && slash::names().any(|name| name.starts_with(line))
}

/// What `draft` does when it is sent: the line of a command, or a prompt
/// with the skills and picked files it names. A line that is neither is not
/// sent, and names nothing.
pub fn acts(draft: Draft<'_>, known: &Known) -> Acts {
    // Most drafts hold none, and this is asked at every key.
    if !draft.text.contains('/') && !draft.text.contains('@') {
        return Acts::default();
    }
    let (start, line) = draft.line();
    let named = || -> Vec<Act> {
        (draft.slashes())
            .filter_map(|span| draft.act(span, known))
            .collect()
    };
    if draft.prompt || !slash::commandlike(line) {
        return Acts {
            named: named(),
            paths: draft.picked_paths(),
            ..Acts::default()
        };
    }
    let own = line.split_whitespace().next().unwrap_or_default();
    let first = Span {
        trigger: Trigger::Slash,
        at: start,
        end: start.saturating_add(own.len()),
    };
    match slash::parse(line) {
        Ok(_) => Acts {
            command: Some(first),
            ..Acts::default()
        },
        // A command's own word stays its own, and a word that is still being
        // typed is the command list's while a command begins so.
        Err(Refused::Unknown(_)) if !commands_have(line) && !command(own) => {
            let named = named();
            match named.first().is_some_and(|act| act.span == first) {
                true => Acts {
                    command: None,
                    named,
                    paths: draft.picked_paths(),
                    leads: true,
                },
                false => Acts::default(),
            }
        }
        Err(_) => Acts::default(),
    }
}

/// The `/` or `@` word at `cursor` that a list may stand under, and whether
/// it is the draft's first word (#1686). `shut` is the word range Esc closed
/// (the list's state, not the draft's).
pub fn listed_word(
    draft: Draft<'_>,
    cursor: usize,
    known: &Known,
    shut: Option<Range>,
) -> Option<(Span, bool)> {
    let span =
        (draft.all_spans().into_iter()).find(|span| span.at < cursor && cursor <= span.end)?;
    if shut == Some(span.range())
        || covered(draft.inert, span.range())
        || draft.taken.iter().any(|t| t.range == span.range())
    {
        return None;
    }
    let (start, line) = draft.line();
    let first = span.at == start;
    let free = match span.trigger {
        Trigger::Slash => match draft.prompt || !slash::commandlike(line) {
            true => true,
            false if first => {
                let own = line.split_whitespace().next().unwrap_or_default();
                slash::parse(line).is_err() && !commands_have(line) && !command(own)
            }
            false => acts(draft, known).leads,
        },
        Trigger::At => draft.prompt || !slash::commandlike(line) || acts(draft, known).leads,
    };
    free.then_some((span, first))
}

/// The word at `cursor` the list of skills is for, and whether it is the
/// draft's first. A key typed one of its bytes at least, and it is
/// not a command's or in one's line.
pub fn listed(draft: Draft<'_>, cursor: usize, known: &Known) -> Option<(Span, bool)> {
    listed_word(draft, cursor, known, None).filter(|(span, _)| span.trigger == Trigger::Slash)
}

/// Whether Enter on a list sends the draft instead of picking: the word
/// under it `acts`, and names the row in focus already. One rule for the
/// lists of `/` and `@`.
pub fn sends(letters: &str, focused: &str, acts: bool) -> bool {
    acts && letters == focused
}

/// Whether `word` is a command's.
fn command(word: &str) -> bool {
    slash::names().any(|name| name == word)
}

/// The skill whose row of the command list puts `line` in the prompt.
pub fn row_of<'a>(line: &'a str, known: &Known) -> Option<&'a str> {
    let id = line.strip_prefix('/')?.strip_suffix(' ')?;
    known.has(id).then_some(id)
}

#[cfg(test)]
mod tests;
