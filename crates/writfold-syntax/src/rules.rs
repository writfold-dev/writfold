//! What stands at a place. [`code`] reads what most languages share from the
//! table; the others add their own shapes and hand the rest to it.
use crate::engine::{Class, LOOK, Parameters, Quote, Scan, Token, line, wordy};

mod markup;
mod script;
mod shell;
mod systems;
mod vocab;

pub(crate) use markup::{css, html, markdown, toml, yaml};
pub(crate) use script::{jsx, script};
pub(crate) use shell::shell;
pub(crate) use systems::{c, python, rust};
pub(crate) use vocab::vocab;

fn listed(list: &str, word: &[u8]) -> bool {
    list.split(' ').any(|one| one.as_bytes() == word)
}

fn word_len(bytes: &[u8]) -> usize {
    (bytes.iter().position(|byte| !wordy(*byte))).unwrap_or(bytes.len())
}

/// A comment of either kind.
fn comment(scan: &mut Scan<'_>) -> Option<Token> {
    let rest = scan.rest();
    if let Some((open, close, nests)) = scan.table.block
        && rest.starts_with(open.as_bytes())
    {
        let len = if nests {
            nested(rest, open.as_bytes(), close)
        } else {
            scan.find(open.len(), close).unwrap_or(rest.len())
        };
        return Some((len, Some(Class::Comment)));
    }
    let starts = |mark: &&str| rest.starts_with(mark.as_bytes());
    (scan.table.line.iter().any(starts)).then(|| (scan.line(), Some(Class::Comment)))
}

/// The length of a comment that holds comments: it reads what it takes.
fn nested(bytes: &[u8], open: &[u8], close: &[u8]) -> usize {
    let (mut at, mut depth) = (0_usize, 0_usize);
    while let Some(rest) = bytes.get(at..).filter(|rest| !rest.is_empty()) {
        if rest.starts_with(open) {
            (depth, at) = (depth.saturating_add(1), at.saturating_add(open.len()));
        } else if rest.starts_with(close) {
            (depth, at) = (depth.saturating_sub(1), at.saturating_add(close.len()));
            if depth == 0 {
                return at;
            }
        } else {
            at = at.saturating_add(1);
        }
    }
    bytes.len()
}

/// The length of the string that starts `skip` bytes on with `quote`'s mark.
/// One that does not close on its line, or at all, ends with its line.
pub(crate) fn quoted(bytes: &[u8], skip: usize, quote: &Quote) -> usize {
    let mut at = skip.saturating_add(quote.open.len());
    let first_line = |from: usize| from.saturating_add(line(bytes.get(from..).unwrap_or_default()));
    let opened = at;
    // The brackets open in the code of a `$(` or `${`.
    let mut holes = 0_usize;
    while let Some(rest) = bytes.get(at..).filter(|rest| !rest.is_empty()) {
        if quote.holes && (rest.starts_with(b"$(") || rest.starts_with(b"${")) {
            (holes, at) = (holes.saturating_add(1), at.saturating_add(2));
            continue;
        }
        if holes > 0 {
            match rest.first() {
                Some(b'(' | b'{') => holes = holes.saturating_add(1),
                Some(b')' | b'}') => holes = holes.saturating_sub(1),
                _ => {}
            }
        } else if rest.starts_with(quote.close) {
            return at.saturating_add(quote.close.len());
        }
        if rest.starts_with(b"\n") && !quote.lines {
            return at;
        }
        let escaped = quote.escape && rest.starts_with(b"\\");
        at = at.saturating_add(if escaped { 2 } else { 1 });
    }
    first_line(opened)
}

/// A string by the table's marks. A quote right after a letter is an
/// apostrophe or something like it, and opens nothing.
fn string(scan: &mut Scan<'_>) -> Option<Token> {
    let rest = scan.rest();
    let quote = (scan.table.quotes.iter()).find(|q| rest.starts_with(q.open.as_bytes()))?;
    if quote.open.starts_with('\'') && wordy(scan.before()) {
        return Some((1, None));
    }
    let len = quoted(rest, 0, quote);
    Some(if quote.escape {
        scan.literal(len)
    } else {
        (len, Some(Class::String))
    })
}

fn number(bytes: &[u8]) -> usize {
    let mut at = 1;
    while let Some(&byte) = bytes.get(at) {
        let sign = matches!(byte, b'+' | b'-')
            && matches!(bytes.get(at.wrapping_sub(1)), Some(b'e' | b'E'))
            && !bytes.starts_with(b"0x");
        let point = byte == b'.'
            && bytes
                .get(at.saturating_add(1))
                .is_some_and(u8::is_ascii_digit);
        if !(byte.is_ascii_alphanumeric() || byte == b'_' || sign || point) {
            break;
        }
        at = at.saturating_add(1);
    }
    at
}

fn shouting(word: &[u8]) -> bool {
    word.len() > 1
        && word.first().is_some_and(u8::is_ascii_uppercase)
        && (word.iter()).all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_')
}

/// Whether the word that starts here is a parameter of the definition whose
/// parentheses are open.
fn parameter(scan: &Scan<'_>, len: usize) -> bool {
    let next = scan.follows(len);
    let colon = next == b':' && scan.peek(len.saturating_add(1)) != b':';
    let starts = matches!(scan.last, b'(' | b',' | b'*' | b'&') || scan.word_before == b"mut";
    // `(name: T` of a method or an arrow is a parameter wherever it stands.
    if scan.table.typed_entries && colon_or_optional(scan, len) && starts {
        return scan.open.last() == Some(&b'(');
    }
    if scan.parameters != Some(scan.open.len()) {
        return false;
    }
    match scan.table.parameters {
        Parameters::None => false,
        Parameters::Typed => colon && starts,
        Parameters::Listed => {
            starts && (colon || matches!(next, b',' | b')' | b'=' | b'?' | b'\n' | 0))
        }
    }
}

fn colon_or_optional(scan: &Scan<'_>, len: usize) -> bool {
    let next = scan.follows(len);
    next == b':' || next == b'?' && scan.peek(len.saturating_add(1)) == b':'
}

/// A word: a keyword, a name by where it stands, or plain.
pub(crate) fn word(scan: &mut Scan<'_>) -> Token {
    let table = scan.table;
    let len = word_len(scan.rest());
    let word = scan.rest().get(..len).unwrap_or_default();
    let naming = scan.naming.take();
    let folded;
    let known = if table.any_case {
        folded = word.to_ascii_lowercase();
        folded.as_slice()
    } else {
        word
    };
    // A member's name is not a keyword: `a.type`, `x.match()`.
    let member = scan.before() == b'.';
    let next = scan.follows(len);
    // `from`, `get` and the like are names where a name can stand.
    let named = listed(table.contextual, known)
        && matches!(next, b'(' | b')' | b',' | b'=' | b'.' | b':' | b';' | b']');
    if !member && !named && listed(table.keywords, known) {
        if listed(table.functions, known) {
            scan.naming = Some(Class::Function);
        } else if listed(table.names, known) {
            scan.naming = Some(Class::Type);
        }
        return (len, Some(Class::Keyword));
    }
    if listed(table.own, word) {
        return (len, Some(Class::Variable));
    }
    if listed(table.constants, known) {
        return (len, Some(Class::Number));
    }
    if listed(table.types, known) && !(table.typed_calls && next == b'(') {
        return (len, Some(Class::Type));
    }
    if let Some(named) = naming {
        scan.opening = named == Class::Function && table.parameters != Parameters::None;
        return (len, Some(named));
    }
    if parameter(scan, len) {
        return (len, Some(Class::Variable));
    }
    // After `:`, `<`, `|` or `&` stands a type, however it is spelt.
    if table.shouting && shouting(word) && !matches!(scan.last, b':' | b'<' | b'|' | b'&') {
        return (len, Some(Class::Number));
    }
    if table.calls && next == b'(' {
        // A method of a class, or of an object: its name then `(` then a
        // body is read as a call, and its parameters are left plain.
        let constructs = table.capitals && word.first().is_some_and(u8::is_ascii_uppercase);
        let class = if constructs {
            Class::Type
        } else {
            Class::Function
        };
        return (len, Some(class));
    }
    let capital = !member && word.first().is_some_and(u8::is_ascii_uppercase);
    (len, (table.capitals && capital).then_some(Class::Type))
}

/// What is left: blanks, brackets, operators and anything else, one byte.
fn mark(scan: &mut Scan<'_>) -> Token {
    let byte = scan.peek(0);
    match byte {
        b'(' | b'[' | b'{' => {
            scan.open.push(byte);
            if byte == b'(' && scan.opening {
                (scan.parameters, scan.opening) = (Some(scan.open.len()), false);
            }
        }
        b')' | b']' | b'}' => {
            if scan.parameters == Some(scan.open.len()) {
                scan.parameters = None;
            }
            scan.open.pop();
        }
        _ => {}
    }
    let operator = scan.table.operators.as_bytes().contains(&byte);
    (1, operator.then_some(Class::Keyword))
}

/// The shapes most languages share.
pub(crate) fn code(scan: &mut Scan<'_>) -> Token {
    if let Some(token) = comment(scan).or_else(|| string(scan)) {
        return token;
    }
    let byte = scan.peek(0);
    if byte.is_ascii_digit() {
        (number(scan.rest()), Some(Class::Number))
    } else if wordy(byte) {
        word(scan)
    } else {
        mark(scan)
    }
}

/// Whether only blanks stand between the line's start and here.
fn blank_before(scan: &Scan<'_>) -> bool {
    let before = scan.bytes.get(..scan.at).unwrap_or_default();
    let mut back = before.iter().rev().take(LOOK);
    back.find(|b| !matches!(b, b' ' | b'\t'))
        .is_none_or(|b| *b == b'\n')
}

/// Whether a line's end stands between the last token and here, with no `\`.
fn newline_before(scan: &Scan<'_>) -> bool {
    let before = scan.bytes.get(..scan.at).unwrap_or_default();
    let mut back = before
        .iter()
        .rev()
        .take(LOOK)
        .skip_while(|b| matches!(b, b' ' | b'\t'));
    match back.next() {
        None => true,
        Some(b'\n') => back.next() != Some(&b'\\'),
        _ => false,
    }
}
