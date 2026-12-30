//! The TOML subset every definition file uses: top-level `key = value`
//! lines, comments, basic and literal strings, integers, and arrays of
//! strings (which may span lines). Anything else is reported, never
//! guessed at; every file in the subset is valid TOML and means the same
//! thing to a full TOML parser.
//!
//! A schema may also allow tables ([`Dialect::Tables`]): standard
//! `[a.b]` headers ([`super::table`]), quoted keys and booleans. Every
//! other schema refuses all three, with the same diagnostics as ever.
//!
//! Every key and value keeps its byte span. A fault is reported and
//! reading goes on at a line boundary: the entry it broke is
//! [`Slot::Broken`], which silences every later check on that key.
use super::Sink;
use super::lex::{Cursor, Fault, integer, string};
use writfold_domain::diag::Span;

pub use super::doc::{Doc, Entry, Slot, Spanned, Table, Text, Value};

/// What a schema's files may use beyond the flat subset.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Dialect {
    /// Top-level `key = value` lines only.
    Flat,
    /// Also `[table]` headers, quoted keys and booleans.
    Tables,
    /// [`Dialect::Tables`] and `[[name]]` rows: a one-name array of tables,
    /// each header a table of its own, in file order (`writfold-flow/1`).
    Rows,
}

impl Dialect {
    /// Whether tables are read at all.
    pub fn tables(self) -> bool {
        matches!(self, Dialect::Tables | Dialect::Rows)
    }
}

/// How reading goes on after a fault in a value.
pub enum Resume {
    /// At the next line.
    Line,
    /// Past the array's closing line, or at the next key.
    Array,
    /// Where the cursor is (an unclosed array, closed at its last item).
    Here,
}

pub type Read<T> = Result<T, (Fault, Resume)>;

/// Read `text`, reporting every fault to `sink`.
pub fn read(text: &str, sink: &mut Sink<'_>) -> Doc {
    read_in(text, sink, Dialect::Flat)
}

/// [`read`] in the dialect of the file's schema.
pub fn read_in(text: &str, sink: &mut Sink<'_>, dialect: Dialect) -> Doc {
    let mut cur = Cursor::at(text, 0);
    let mut doc = Doc::default();
    let mut target = Target::Top;
    let mut scratch: Vec<Entry> = Vec::new();
    loop {
        cur.space();
        let Some(first) = cur.peek() else {
            stray(&mut cur, sink);
            return doc;
        };
        let start = cur.pos;
        if first == '[' && dialect.tables() {
            target = super::table::header(&mut cur, &mut doc, sink, dialect == Dialect::Rows);
            scratch.clear();
            continue;
        }
        let entry = match entry(&mut cur, dialect) {
            Ok(entry) => entry,
            Err((fault, resume)) => {
                sink.fault(fault);
                skip(&mut cur, resume);
                match key_of(text, start) {
                    Some(key) if first != '[' => Entry {
                        key,
                        value: Slot::Broken,
                    },
                    _ => continue,
                }
            }
        };
        let into = match target {
            Target::Top => &mut doc.entries,
            Target::Table(at) => match doc.tables.get_mut(at) {
                Some(t) => &mut t.entries,
                None => &mut scratch,
            },
            Target::Discard => &mut scratch,
        };
        twice(into, entry, sink);
    }
}

/// The control characters met in comments and the lone carriage returns
/// between lines, each reported once: TOML 1.0 refuses both (#290).
fn stray(cur: &mut Cursor<'_>, sink: &mut Sink<'_>) {
    let mut seen = std::mem::take(&mut cur.stray);
    seen.sort_unstable();
    seen.dedup();
    for at in seen {
        let lone = cur.slice(at, cur.text.len()).starts_with('\r');
        let (why, help) = match lone {
            true => (
                "a carriage return not followed by a line feed",
                "end lines with \\n or \\r\\n",
            ),
            false => (
                "a control character in a comment",
                "remove it from the comment",
            ),
        };
        let width = cur
            .slice(at, cur.text.len())
            .chars()
            .next()
            .map_or(1, char::len_utf8);
        let fault = Fault::new(
            "syntax.escape",
            Span::new(at, at.saturating_add(width)),
            why.into(),
            "",
        );
        sink.fault(fault.help(help.into()));
    }
}

/// Where the entries after a header go.
pub enum Target {
    Top,
    Table(usize),
    /// A header that was refused: its entries are read, and dropped.
    Discard,
}

fn twice(into: &mut Vec<Entry>, entry: Entry, sink: &mut Sink<'_>) {
    let Some(first) = into.iter().find(|e| e.key.value == entry.key.value) else {
        into.push(entry);
        return;
    };
    let line = sink.at(first.key.span).line;
    let why = format!("`{}` is given twice", entry.key.value);
    let d = sink.error("key.twice", Some(entry.key.span), why);
    d.label("given again");
    d.help("remove one of the two lines".into());
    d.note(format!("first given on line {line}"));
}

/// The key a broken line starts with, if it has one followed by `=`.
fn key_of(text: &str, start: usize) -> Option<Spanned<String>> {
    let cur = Cursor::at(text, start);
    if !cur.at_key_line() {
        return None;
    }
    let rest = text.get(start..)?;
    let end = super::lex::key_len(rest);
    let span = Span::new(start, start.saturating_add(end));
    let value = rest.get(..end)?.to_owned();
    Some(Spanned { value, span })
}

fn skip(cur: &mut Cursor<'_>, resume: Resume) {
    match resume {
        Resume::Here => {}
        Resume::Line => cur.skip_line(),
        Resume::Array => loop {
            let end = cur.line_end();
            if cur.slice(cur.pos, end).contains(']') || cur.pos >= cur.text.len() {
                cur.skip_line();
                return;
            }
            cur.skip_line();
            let mut probe = Cursor::at(cur.text, cur.pos);
            probe.space();
            if probe.at_key_line() || probe.peek().is_none() {
                cur.pos = probe.pos;
                return;
            }
        },
    }
}

/// A fault from `from` to the end of the line; reading goes on at the
/// next line.
pub fn line_fault(code: &'static str, cur: &Cursor<'_>, from: usize, why: &str) -> (Fault, Resume) {
    let end = cur.line_end().max(from);
    let fault = Fault::new(code, Span::new(from, end), why.into(), "");
    (fault, Resume::Line)
}

/// A fault on the one character at the cursor (none at a line end).
pub fn here_fault(cur: &Cursor<'_>, why: String, label: &'static str) -> (Fault, Resume) {
    let at = cur.pos;
    let size = cur.peek().filter(|c| !matches!(c, '\n' | '\r'));
    let span = Span::new(at, at.saturating_add(size.map_or(0, char::len_utf8)));
    (
        Fault::new("syntax.expected", span, why, label),
        Resume::Line,
    )
}

/// A quoted key (basic or literal string) of a [`Dialect::Tables`] file.
pub fn quoted_key(cur: &mut Cursor<'_>) -> Read<Spanned<String>> {
    let start = cur.pos;
    let s = string(cur).map_err(|mut f| {
        if f.code == "syntax.unclosed-string" {
            f.message = "this quoted key is not closed on its line".into();
            let q = cur
                .slice(start, cur.text.len())
                .chars()
                .next()
                .unwrap_or('"');
            f.help = Some(format!("add `{q}` at the end of the key"));
        }
        (f, Resume::Line)
    })?;
    if s.value.text.is_empty() || s.value.text.contains('\n') {
        let why = "a quoted key is one non-empty line of text";
        let fault = Fault::new("syntax.expected", s.span, why.into(), "");
        let fault = fault.help("write the key between the quotes".into());
        return Err((fault, Resume::Line));
    }
    Ok(Spanned {
        value: s.value.text,
        span: s.span,
    })
}

fn key(cur: &mut Cursor<'_>, dialect: Dialect) -> Read<Spanned<String>> {
    let start = cur.pos;
    if dialect.tables() && matches!(cur.peek(), Some('"' | '\'')) {
        return quoted_key(cur);
    }
    if cur.peek() == Some('[') {
        let (fault, resume) = line_fault(
            "syntax.subset",
            cur,
            start,
            "tables are not used in these files",
        );
        let fault = fault.help("remove this line: keys are written at the top level".into());
        return Err((fault, resume));
    }
    cur.pos = cur
        .pos
        .saturating_add(super::lex::key_len(cur.slice(start, cur.text.len())));
    let value = cur.slice(start, cur.pos).to_owned();
    let span = Span::new(start, cur.pos);
    if !value.is_empty() {
        return Ok(Spanned { value, span });
    }
    Err(match cur.peek() {
        Some('"' | '\'') => line_fault(
            "syntax.subset",
            cur,
            start,
            "quoted keys are not used in these files",
        ),
        _ => here_fault(cur, "expected a key".into(), "expected `key = value`"),
    })
}

/// One `key = value` line.
fn entry(cur: &mut Cursor<'_>, dialect: Dialect) -> Read<Entry> {
    let start = cur.pos;
    let key = key(cur, dialect)?;
    cur.blank();
    if cur.peek() == Some('.') {
        let (fault, resume) = line_fault(
            "syntax.subset",
            cur,
            start,
            "dotted keys are not used in these files",
        );
        return Err((fault.help("write one top-level key".into()), resume));
    }
    if cur.peek() != Some('=') {
        let why = format!("expected `=` after `{}`", key.value);
        return Err(here_fault(cur, why, "expected `=`"));
    }
    cur.bump();
    cur.blank();
    let value = value(cur, dialect)?;
    cur.blank();
    match cur.peek() {
        None => {}
        Some('\n') => {
            cur.bump();
        }
        Some('\r') if cur.rest().starts_with("\r\n") => {
            cur.pos = cur.pos.saturating_add(2);
        }
        Some(_) => {
            let why = "expected the end of the line";
            let (mut fault, resume) = line_fault("syntax.expected", cur, cur.pos, why);
            fault.label = "unexpected after the value";
            return Err((fault, resume));
        }
    }
    let value = Slot::Value(value);
    Ok(Entry { key, value })
}

fn value(cur: &mut Cursor<'_>, dialect: Dialect) -> Read<Spanned<Value>> {
    match cur.peek() {
        Some('"' | '\'') => {
            let s = string(cur).map_err(|f| (f, Resume::Line))?;
            let span = s.span;
            Ok(Spanned {
                value: Value::Str(s.value),
                span,
            })
        }
        Some('[') => super::array::array(cur),
        Some(c) if c.is_ascii_digit() || c == '+' || c == '-' => {
            let n = integer(cur).map_err(|f| (f, Resume::Line))?;
            Ok(Spanned {
                value: Value::Int(n.value),
                span: n.span,
            })
        }
        Some('{') => Err(line_fault(
            "syntax.subset",
            cur,
            cur.pos,
            "inline tables are not used in these files",
        )),
        Some(c) if c.is_alphabetic() => match (dialect, bool_word(cur)) {
            (Dialect::Tables | Dialect::Rows, Some(b)) => {
                let start = cur.pos;
                cur.pos = cur.pos.saturating_add(if b { 4 } else { 5 });
                Ok(Spanned {
                    value: Value::Bool(b),
                    span: Span::new(start, cur.pos),
                })
            }
            _ => Err((super::array::word(cur), Resume::Line)),
        },
        _ => {
            let label = "expected a string, an integer or an array of strings";
            Err(here_fault(cur, "expected a value after `=`".into(), label))
        }
    }
}

/// `true` or `false` as a whole word at the cursor.
fn bool_word(cur: &Cursor<'_>) -> Option<bool> {
    let rest = cur.rest();
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .unwrap_or(rest.len());
    match rest.get(..end).unwrap_or_default() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}
