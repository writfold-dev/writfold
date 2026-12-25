//! The one lexer. A language's [`Table`] and its rule say what stands at a
//! place; [`spans`] alone moves along the text and makes the spans, so what
//! is promised of them is promised for every table and rule, whatever they
//! say:
//!
//! - it moves forward at every step, so it ends;
//! - a step ends inside the text, on a character's boundary;
//! - so the spans are in order, do not overlap and cut no character.
//!
//! Time is linear in the text: a rule reads what it takes, and looks no
//! further than [`LOOK`] bytes past it, apart from the one search for the end
//! of a comment or a string that may run over lines ([`Scan::find`]).

/// What a run of text is. The rest of the text has no span.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Class {
    Comment,
    /// Keywords and operators, and a tag's name.
    Keyword,
    Function,
    /// A parameter and `self`.
    Variable,
    String,
    /// Numbers and constants.
    Number,
    Type,
}

/// Bytes `start..end` of the text are of `class`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub class: Class,
}

/// A string's marks.
pub(crate) struct Quote {
    pub(crate) open: &'static str,
    pub(crate) close: &'static [u8],
    /// Whether `\` takes the next character with it.
    pub(crate) escape: bool,
    /// Whether `$(` and `${` open code in it: its closing mark inside that
    /// code does not end it.
    pub(crate) holes: bool,
    /// Whether it may run over lines. One that does not, or does not close,
    /// ends with its line.
    pub(crate) lines: bool,
}

pub(crate) const fn quote(
    open: &'static str,
    close: &'static [u8],
    escape: bool,
    lines: bool,
) -> Quote {
    Quote {
        open,
        close,
        escape,
        lines,
        holes: false,
    }
}

/// Which names in a definition's parentheses are parameters.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Parameters {
    None,
    /// A name a `:` follows.
    Typed,
    /// A name that starts an entry.
    Listed,
}

pub(crate) struct Table {
    pub(crate) rule: fn(&mut Scan<'_>) -> Token,
    /// Marks that make the rest of a line a comment.
    pub(crate) line: &'static [&'static str],
    /// Marks of a comment that may run over lines, and whether they nest.
    pub(crate) block: Option<(&'static str, &'static [u8], bool)>,
    pub(crate) quotes: &'static [Quote],
    pub(crate) keywords: &'static str,
    pub(crate) types: &'static str,
    /// Words drawn as numbers are.
    pub(crate) constants: &'static str,
    /// Keywords after which the next word names a function.
    pub(crate) functions: &'static str,
    /// Keywords after which the next word names a type.
    pub(crate) names: &'static str,
    /// Bytes that are operators, drawn as keywords are.
    pub(crate) operators: &'static str,
    /// Words for the value a method is called on.
    pub(crate) own: &'static str,
    /// A word before `(` is a function.
    pub(crate) calls: bool,
    /// A word starting with a capital is a type.
    pub(crate) capitals: bool,
    /// Keywords are read whatever their case.
    pub(crate) any_case: bool,
    pub(crate) parameters: Parameters,
    /// `(name: T` is a parameter even of a definition that no keyword opens.
    pub(crate) typed_entries: bool,
    /// Keywords that are names where a name can stand.
    pub(crate) contextual: &'static str,
    /// An ALL_CAPS word is a constant.
    pub(crate) shouting: bool,
    /// A type's name before `(` is a call.
    pub(crate) typed_calls: bool,
}

/// The most a rule looks ahead of what it takes.
pub(crate) const LOOK: usize = 256;

/// Where the next step starts: `len` bytes on from `at`, at least one, not
/// past the text and not inside a character.
pub(crate) fn advance(bytes: &[u8], at: usize, len: usize) -> usize {
    let mut end = at.saturating_add(len.max(1)).min(bytes.len());
    // A continuation byte belongs to the character before it.
    while bytes.get(end).is_some_and(|byte| byte & 0xC0 == 0x80) {
        end = end.saturating_add(1);
    }
    end
}

/// Where the lexer stands, and the little it remembers.
pub(crate) struct Scan<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) table: &'static Table,
    pub(crate) at: usize,
    /// The last byte that was not blank, outside comments: `a` for any word.
    pub(crate) last: u8,
    /// The word before this one, if nothing but blanks stands between.
    pub(crate) word_before: &'a [u8],
    /// What the next word names, after a keyword that defines something.
    pub(crate) naming: Option<Class>,
    /// The brackets that are open, the innermost last.
    pub(crate) open: Vec<u8>,
    /// The depth at which the parameters of a definition stand.
    pub(crate) parameters: Option<usize>,
    /// A definition's name has been read and its `(` is to come.
    pub(crate) opening: bool,
    /// The words that end the heredocs still to be read.
    pub(crate) heredocs: Vec<&'a [u8]>,
    /// Inside a tag of markup, a block of CSS, or the like.
    pub(crate) inside: usize,
    /// Where the string with escapes that is being read ends.
    literal: usize,
    /// Closing marks that are not in the rest of the text, so that each is
    /// looked for to the end only once.
    absent: Vec<&'static [u8]>,
}

impl<'a> Scan<'a> {
    /// The next `len` bytes are a string in which `\` escapes: it is given
    /// in pieces, each escape apart.
    pub(crate) fn literal(&mut self, len: usize) -> Token {
        self.literal = self.at.saturating_add(len);
        self.piece()
    }

    fn piece(&self) -> Token {
        let left = self.literal.saturating_sub(self.at);
        let rest = self.rest().get(..left).unwrap_or_else(|| self.rest());
        if !rest.starts_with(b"\\") {
            let plain = rest.iter().position(|byte| *byte == b'\\');
            return (plain.unwrap_or(left), Some(Class::String));
        }
        let len = match rest.get(1) {
            Some(b'x') => 4,
            Some(b'u') if rest.get(2) == Some(&b'{') => (rest.iter().take(12))
                .position(|byte| *byte == b'}')
                .map_or(2, |at| at.saturating_add(1)),
            Some(b'u') => 6,
            _ => 2,
        };
        (len.min(left), Some(Class::Number))
    }

    pub(crate) fn rest(&self) -> &'a [u8] {
        self.bytes.get(self.at..).unwrap_or_default()
    }

    pub(crate) fn peek(&self, ahead: usize) -> u8 {
        self.rest().get(ahead).copied().unwrap_or(0)
    }

    pub(crate) fn before(&self) -> u8 {
        let at = self.at.checked_sub(1);
        at.and_then(|at| self.bytes.get(at))
            .copied()
            .unwrap_or(b'\n')
    }

    /// Bytes from here to the line's end.
    pub(crate) fn line(&self) -> usize {
        line(self.rest())
    }

    /// The length up to and with `close`, looked for after `open` bytes. A
    /// mark that is not there is remembered and not looked for again.
    pub(crate) fn find(&mut self, open: usize, close: &'static [u8]) -> Option<usize> {
        if self.absent.contains(&close) {
            return None;
        }
        let after = self.rest().get(open..).unwrap_or_default();
        let found = (after.windows(close.len().max(1))).position(|window| window == close);
        if found.is_none() {
            self.absent.push(close);
        }
        found.map(|at| at.saturating_add(open).saturating_add(close.len()))
    }

    /// The first byte after `from` bytes that is not a space or a tab.
    pub(crate) fn follows(&self, from: usize) -> u8 {
        let after = self.rest().get(from..).unwrap_or_default();
        (after.iter().take(LOOK))
            .copied()
            .find(|byte| !matches!(byte, b' ' | b'\t'))
            .unwrap_or(0)
    }
}

pub(crate) fn line(bytes: &[u8]) -> usize {
    (bytes.iter().position(|byte| *byte == b'\n')).unwrap_or(bytes.len())
}

/// What stands at a place: how long it is, and its class if it has one.
pub(crate) type Token = (usize, Option<Class>);

pub(crate) fn spans(text: &str, table: &'static Table) -> Vec<Span> {
    let mut scan = Scan {
        bytes: text.as_bytes(),
        table,
        at: 0,
        last: b'\n',
        word_before: b"",
        naming: None,
        open: Vec::new(),
        parameters: None,
        opening: false,
        heredocs: Vec::new(),
        inside: 0,
        absent: Vec::new(),
        literal: 0,
    };
    let mut out: Vec<Span> = Vec::new();
    while scan.at < scan.bytes.len() {
        let (len, class) = if scan.at < scan.literal {
            scan.piece()
        } else {
            (table.rule)(&mut scan)
        };
        let end = advance(scan.bytes, scan.at, len);
        if let Some(class) = class {
            match out.last_mut() {
                Some(last) if last.end == scan.at && last.class == class => last.end = end,
                _ => out.push(Span {
                    start: scan.at,
                    end,
                    class,
                }),
            }
        }
        remember(&mut scan, end, class);
        scan.at = end;
    }
    out
}

/// Keep what the next step may ask of this one.
fn remember(scan: &mut Scan<'_>, end: usize, class: Option<Class>) {
    let token = scan.bytes.get(scan.at..end).unwrap_or_default();
    // A string given in pieces is one string to whatever follows it.
    if scan.at < scan.literal {
        (scan.last, scan.word_before) = (b'"', b"");
        return;
    }
    if class == Some(Class::Comment) || token.iter().all(u8::is_ascii_whitespace) {
        return;
    }
    let first = token.first().copied().unwrap_or(0);
    if wordy(first) {
        (scan.last, scan.word_before) = (b'a', token);
    } else {
        (scan.last, scan.word_before) = (token.last().copied().unwrap_or(0), b"");
    }
}

/// Whether a byte can be part of a word. Every byte of a character beyond
/// ASCII is, so that a word never ends inside one.
pub(crate) fn wordy(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}
