//! SQL, Lean and Markdown, read by a small lexer: comments, strings, numbers
//! and keywords, and for Markdown headings, code and links.
use crate::{Class, Language, Span};

const SQL: &str = "add all alter and as asc begin between by case check column commit constraint create cross default delete desc distinct drop else end exists foreign from full group having if in index inner insert intersect into is join key left like limit not null offset on or order outer primary references returning right rollback select set table then transaction trigger union unique update using values view when where window with";

const LEAN: &str = "abbrev axiom by calc class decreasing_by def deriving do else end example extends for fun have if import in inductive instance let macro match mutual namespace open opaque partial private protected section set_option show structure syntax termination_by theorem then universe variable where with";

const SQL_TYPES: &str = "bigint blob boolean char date decimal double float int integer json numeric real serial smallint text time timestamp uuid varchar";

struct Lexer<'a> {
    text: &'a str,
    at: usize,
    out: Vec<Span>,
}

impl Lexer<'_> {
    fn rest(&self) -> &str {
        self.text.get(self.at..).unwrap_or_default()
    }

    /// The next `len` bytes are of `class`, if it names one.
    fn take(&mut self, len: usize, class: Option<Class>) {
        let end = self.at.saturating_add(len.max(1)).min(self.text.len());
        if let Some(class) = class {
            self.out.push(Span {
                start: self.at,
                end,
                class,
            });
        }
        self.at = end;
    }

    /// Up to and with `close`, looked for after `open` bytes; else to the end.
    fn through(&self, open: usize, close: &str) -> usize {
        let after = self.rest().get(open..).unwrap_or_default();
        after.find(close).map_or(self.rest().len(), |found| {
            found.saturating_add(open).saturating_add(close.len())
        })
    }

    fn line(&self) -> usize {
        self.rest().find('\n').unwrap_or(self.rest().len())
    }

    /// A word, a number or one character of code.
    fn word(&mut self, keywords: &str, types: &str, fold: bool) {
        let len = (self.rest())
            .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '\''))
            .unwrap_or(self.rest().len());
        let Some(first) = self.rest().chars().next() else {
            return;
        };
        if len == 0 {
            let operator = "=<>+-*/|:→←↔∀∃∧∨¬≤≥≠".contains(first);
            return self.take(first.len_utf8(), operator.then_some(Class::Keyword));
        }
        let word = self.rest().get(..len).unwrap_or_default();
        let word = if fold {
            word.to_ascii_lowercase()
        } else {
            word.to_owned()
        };
        let listed = |list: &str| list.split(' ').any(|one| one == word);
        let class = if first.is_ascii_digit() {
            Some(Class::Number)
        } else if listed(keywords) {
            Some(Class::Keyword)
        } else if listed(types) || (!fold && first.is_uppercase()) {
            Some(Class::Type)
        } else {
            None
        };
        self.take(len, class);
    }

    fn sql(&mut self) {
        let rest = self.rest();
        if rest.starts_with("--") {
            self.take(self.line(), Some(Class::Comment));
        } else if rest.starts_with("/*") {
            self.take(self.through(2, "*/"), Some(Class::Comment));
        } else if rest.starts_with('\'') {
            self.take(self.through(1, "'"), Some(Class::String));
        } else {
            self.word(SQL, SQL_TYPES, true);
        }
    }

    fn lean(&mut self) {
        let rest = self.rest();
        if rest.starts_with("--") {
            self.take(self.line(), Some(Class::Comment));
        } else if rest.starts_with("/-") {
            self.take(self.through(2, "-/"), Some(Class::Comment));
        } else if rest.starts_with('"') {
            self.take(self.through(1, "\""), Some(Class::String));
        } else {
            self.word(LEAN, "", false);
        }
    }

    /// One line of Markdown, or a whole fence.
    fn markdown(&mut self) {
        let start = self.at == 0 || self.text.get(..self.at).is_some_and(|t| t.ends_with('\n'));
        let rest = self.rest();
        if start && (rest.starts_with("```") || rest.starts_with("~~~")) {
            let fence = if rest.starts_with('`') {
                "\n```"
            } else {
                "\n~~~"
            };
            self.take(self.through(3, fence), Some(Class::String));
        } else if start && rest.starts_with('#') {
            self.take(self.line(), Some(Class::Keyword));
        } else if rest.starts_with('`') {
            let line = self.line();
            let close = rest.get(1..line).and_then(|after| after.find('`'));
            match close {
                Some(found) => self.take(found.saturating_add(2), Some(Class::String)),
                None => self.take(1, None),
            }
        } else if rest.starts_with("](") {
            self.take(2, None);
            let to = self.rest().find([')', '\n']).unwrap_or(self.rest().len());
            if to > 0 {
                self.take(to, Some(Class::Function));
            }
        } else {
            let len = rest.chars().next().map_or(1, char::len_utf8);
            self.take(len, None);
        }
    }
}

pub(crate) fn spans(text: &str, language: Language) -> Vec<Span> {
    let mut lexer = Lexer {
        text,
        at: 0,
        out: Vec::new(),
    };
    while lexer.at < text.len() {
        match language {
            Language::Sql => lexer.sql(),
            Language::Lean => lexer.lean(),
            _ => lexer.markdown(),
        }
    }
    lexer.out
}
