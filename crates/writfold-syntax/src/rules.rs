//! What stands at a place. [`code`] reads what most languages share from the
//! table; the others add their own shapes and hand the rest to it.
use crate::engine::{Class, LOOK, Parameters, Quote, Scan, Token, line, wordy};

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

/// `r"..."` and `br##"..."##`: the length, when one starts here.
fn raw(bytes: &[u8]) -> Option<usize> {
    let prefix = usize::from(matches!(bytes.first(), Some(b'b' | b'c')));
    let after = bytes.get(prefix..)?.strip_prefix(b"r")?;
    let hashes = after.iter().take(LOOK).take_while(|b| **b == b'#').count();
    after.get(hashes..)?.strip_prefix(b"\"")?;
    let body = prefix.saturating_add(hashes).saturating_add(2);
    let mut at = body;
    while let Some(rest) = bytes.get(at..).filter(|rest| !rest.is_empty()) {
        let closes = rest
            .strip_prefix(b"\"")
            .is_some_and(|tail| tail.iter().take(hashes).filter(|b| **b == b'#').count() == hashes);
        at = at.saturating_add(1);
        if closes {
            return Some(at.saturating_add(hashes));
        }
    }
    Some(bytes.len())
}

/// `#[...]` or `#![...]`, when it closes on its line and soon.
fn attribute(bytes: &[u8]) -> Option<usize> {
    if !(bytes.starts_with(b"#[") || bytes.starts_with(b"#![")) {
        return None;
    }
    let mut depth = 0_usize;
    for (at, byte) in bytes.iter().enumerate().take(LOOK) {
        match byte {
            b'[' => depth = depth.saturating_add(1),
            b']' if depth == 1 => return Some(at.saturating_add(1)),
            b']' => depth = depth.saturating_sub(1),
            b'\n' => return None,
            _ => {}
        }
    }
    None
}

pub(crate) fn rust(scan: &mut Scan<'_>) -> Token {
    let rest = scan.rest();
    if !wordy(scan.before())
        && let Some(len) = raw(rest)
    {
        return (len, Some(Class::String));
    }
    if let Some(len) = attribute(rest) {
        return (len, Some(Class::Function));
    }
    const PAIRS: [&[u8]; 7] = [b"&&", b"||", b"<=", b">=", b"!=", b"->", b"=>"];
    if PAIRS.iter().any(|pair| rest.starts_with(pair)) {
        return (2, Some(Class::Keyword));
    }
    match scan.peek(0) {
        // A character, or else a lifetime, which opens nothing.
        b'\'' => {
            let inside = rest.get(1..).unwrap_or_default();
            let close = inside.iter().take(12).position(|b| *b == b'\'');
            let escaped = inside.first() == Some(&b'\\');
            let one = |at: usize| {
                let text = inside.get(..at).unwrap_or_default();
                text.iter().filter(|b| **b & 0xC0 != 0x80).count() == 1
            };
            match close {
                // `'\''`: the quote after the backslash does not close it.
                Some(1) if escaped => (4, Some(Class::String)),
                Some(at) if escaped || one(at) => (at.saturating_add(2), Some(Class::String)),
                _ => (1, None),
            }
        }
        byte if wordy(byte) && !byte.is_ascii_digit() => {
            let len = word_len(rest);
            if rest.get(len) == Some(&b'!') && rest.get(len.saturating_add(1)) != Some(&b'=') {
                scan.naming = None;
                return (len.saturating_add(1), Some(Class::Function));
            }
            word(scan)
        }
        _ => code(scan),
    }
}

/// A string after its prefix: `f"..."`, `rb'...'`.
pub(crate) fn python(scan: &mut Scan<'_>) -> Token {
    let rest = scan.rest();
    let len = word_len(rest);
    let prefixed = (1..=2).contains(&len)
        && !wordy(scan.before())
        && (rest.iter().take(len)).all(|b| b"rbfuRBFU".contains(b));
    let after = rest.get(len..).unwrap_or_default();
    if prefixed
        && let Some(quote) =
            (scan.table.quotes.iter()).find(|q| after.starts_with(q.open.as_bytes()))
    {
        let raw = (rest.iter().take(len)).any(|b| b"rR".contains(b));
        let all = quoted(rest, len, quote);
        return if raw {
            (all, Some(Class::String))
        } else {
            scan.literal(all)
        };
    }
    // A decorator.
    if scan.peek(0) == b'@' && matches!(scan.last, b'\n' | b':' | b')' | b'a') {
        let name = word_len(rest.get(1..).unwrap_or_default());
        return (name.saturating_add(1), Some(Class::Function));
    }
    code(scan)
}

/// A template literal, with the templates and braces inside its `${}`.
fn template(bytes: &[u8]) -> usize {
    // Each open level: the braces open inside a `${`.
    let mut braces: Vec<usize> = Vec::new();
    let (mut at, mut text) = (1_usize, true);
    while let Some(rest) = bytes.get(at..).filter(|rest| !rest.is_empty()) {
        let mut step = 1;
        match rest.first() {
            Some(b'\\') => step = 2,
            Some(b'`') if text => match braces.is_empty() {
                true => return at.saturating_add(1),
                false => text = false,
            },
            Some(b'`') => text = true,
            Some(b'$') if text && rest.starts_with(b"${") => {
                braces.push(0);
                (text, step) = (false, 2);
            }
            Some(b'{') if !text => {
                if let Some(open) = braces.last_mut() {
                    *open = open.saturating_add(1);
                }
            }
            Some(b'}') if !text => match braces.last_mut() {
                Some(0) => {
                    braces.pop();
                    text = true;
                }
                Some(open) => *open = open.saturating_sub(1),
                None => text = true,
            },
            _ => {}
        }
        at = at.saturating_add(step);
    }
    // It does not close: its first line.
    line(bytes)
}

/// The length of the regular expression that starts here, when what stands
/// before says it cannot be a division and it closes on its line.
fn expression(scan: &Scan<'_>) -> Option<usize> {
    let before = scan.word_before;
    let opens = matches!(
        scan.last,
        b'(' | b',' | b'=' | b':' | b'[' | b'!' | b'&' | b'|' | b'?' | b'{' | b';' | b'\n'
    ) || matches!(before, b"return" | b"typeof" | b"case");
    if !opens || matches!(scan.peek(1), b'/' | b'*' | b'>' | b' ') {
        return None;
    }
    let mut class = false;
    let mut at = 1_usize;
    while at < LOOK {
        match scan.peek(at) {
            b'\n' | 0 => return None,
            b'\\' => at = at.saturating_add(1),
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => {
                let flags = word_len(scan.rest().get(at.saturating_add(1)..).unwrap_or_default());
                return Some(at.saturating_add(1).saturating_add(flags));
            }
            _ => {}
        }
        at = at.saturating_add(1);
    }
    None
}

pub(crate) fn script(scan: &mut Scan<'_>) -> Token {
    match scan.peek(0) {
        b'`' => {
            let len = template(scan.rest());
            scan.literal(len)
        }
        b'/' => {
            match comment(scan).or_else(|| expression(scan).map(|len| (len, Some(Class::String)))) {
                Some(token) => token,
                None => mark(scan),
            }
        }
        b'$' => word_from_dollar(scan),
        _ => code(scan),
    }
}

/// `$name` is one word.
fn word_from_dollar(scan: &mut Scan<'_>) -> Token {
    let name = word_len(scan.rest().get(1..).unwrap_or_default());
    let call = scan.follows(name.saturating_add(1)) == b'(';
    (name.saturating_add(1), call.then_some(Class::Function))
}

/// JavaScript with tags in it.
pub(crate) fn jsx(scan: &mut Scan<'_>) -> Token {
    let byte = scan.peek(0);
    // `inside` is 1 within a tag's `<...>`.
    if scan.inside == 0 && byte == b'<' {
        let slash = usize::from(scan.peek(1) == b'/');
        let name = scan
            .rest()
            .get(slash.saturating_add(1)..)
            .unwrap_or_default();
        let len = word_len(name);
        // `a<b` and `Vec<T>` are not tags: a tag does not follow a word.
        let opens = slash == 1 || !matches!(scan.last, b'a' | b')' | b']');
        if opens && len > 0 {
            let next = name.get(len).copied().unwrap_or(0);
            if matches!(next, b' ' | b'>' | b'/' | b'\n' | b'.' | b'-') {
                scan.inside = 2;
                return (slash.saturating_add(1), None);
            }
        }
    } else if scan.inside == 2 {
        scan.inside = 1;
        return (word_len(scan.rest()), Some(Class::Keyword));
    } else if scan.inside == 1 {
        let value = scan.parameters.is_none() && !scan.open.is_empty();
        match byte {
            b'>' => {
                scan.inside = 0;
                return (1, None);
            }
            _ if wordy(byte) && !value && matches!(scan.follows(word_len(scan.rest())), b'=') => {
                return (word_len(scan.rest()), Some(Class::Function));
            }
            b'{' => scan.inside = 0,
            _ => {}
        }
    }
    script(scan)
}

pub(crate) fn c(scan: &mut Scan<'_>) -> Token {
    let rest = scan.rest();
    let start = matches!(scan.last, b'\n') || scan.before() == b'\n';
    if scan.peek(0) == b'#' && (start || blank_before(scan)) {
        let gap = rest
            .iter()
            .skip(1)
            .take(LOOK)
            .take_while(|b| **b == b' ')
            .count();
        let name = word_len(rest.get(gap.saturating_add(1)..).unwrap_or_default());
        return (
            gap.saturating_add(name).saturating_add(1),
            Some(Class::Keyword),
        );
    }
    if scan.peek(0) == b'<' && scan.word_before == b"include" {
        let close = rest
            .iter()
            .take(LOOK)
            .position(|b| *b == b'>' || *b == b'\n');
        if let Some(at) = close {
            return (at.saturating_add(1), Some(Class::String));
        }
    }
    if rest.starts_with(b"R\"(") {
        return (scan.find(3, b")\"").unwrap_or(3), Some(Class::String));
    }
    code(scan)
}

/// Whether only blanks stand between the line's start and here.
fn blank_before(scan: &Scan<'_>) -> bool {
    let before = scan.bytes.get(..scan.at).unwrap_or_default();
    let mut back = before.iter().rev().take(LOOK);
    back.find(|b| !matches!(b, b' ' | b'\t'))
        .is_none_or(|b| *b == b'\n')
}

/// The bodies of the heredocs opened on the line that just ended.
fn heredocs(scan: &mut Scan<'_>) -> Token {
    let rest = scan.rest();
    let mut at = 1_usize;
    for end in std::mem::take(&mut scan.heredocs) {
        while let Some(body) = rest.get(at..).filter(|body| !body.is_empty()) {
            let len = line(body);
            let text = body.get(..len).unwrap_or_default();
            at = at.saturating_add(len).saturating_add(1);
            let tabs = text.iter().take_while(|b| **b == b'\t').count();
            if text.get(tabs..) == Some(end) {
                break;
            }
        }
    }
    (at.saturating_sub(1), Some(Class::String))
}

pub(crate) fn shell(scan: &mut Scan<'_>) -> Token {
    let byte = scan.peek(0);
    let rest = scan.rest();
    if byte == b'\n' && !scan.heredocs.is_empty() {
        scan.last = b'\n';
        return heredocs(scan);
    }
    if byte == b'\\' {
        return (2, None);
    }
    // `$#`, `${#a}` and `a#b` hold no comment.
    if byte == b'#' && !(scan.before().is_ascii_whitespace() || b";|&(".contains(&scan.before())) {
        return (1, None);
    }
    if rest.starts_with(b"<<") && !rest.starts_with(b"<<<") {
        let skip = 2 + usize::from(scan.peek(2) == b'-');
        let after = rest.get(skip..).unwrap_or_default();
        let gap = after.iter().take(LOOK).take_while(|b| **b == b' ').count();
        let quoted = after
            .get(gap)
            .is_some_and(|b| matches!(b, b'\'' | b'"' | b'\\'));
        let name = after
            .get(gap.saturating_add(usize::from(quoted))..)
            .unwrap_or_default();
        let len = word_len(name);
        if len > 0 && scan.heredocs.len() < 8 && !name.first().is_some_and(u8::is_ascii_digit) {
            scan.heredocs.push(name.get(..len).unwrap_or_default());
        }
        return (skip, Some(Class::Keyword));
    }
    if byte == b'$' {
        // `$name`: plain. `$(`, `${`: the bracket is read next.
        let name = word_len(rest.get(1..).unwrap_or_default());
        return (name.saturating_add(1), None);
    }
    if let Some(token) = comment(scan).or_else(|| string(scan)) {
        return token;
    }
    if byte.is_ascii_whitespace() || b";|&()<>{}=!`".contains(&byte) {
        return mark(scan);
    }
    // A word runs to a blank or a mark.
    let len = (rest.iter())
        .position(|b| b.is_ascii_whitespace() || b";|&()<>{}=\"'$`\\".contains(b))
        .unwrap_or(rest.len());
    let word = rest.get(..len).unwrap_or_default();
    let starts = matches!(scan.last, b'\n' | b';' | b'|' | b'&' | b'(' | b'{' | b'`')
        || matches!(
            scan.word_before,
            b"then" | b"do" | b"else" | b"if" | b"elif" | b"while"
        )
        || newline_before(scan);
    let assigned = rest.get(len) == Some(&b'=');
    if starts && !assigned && listed(scan.table.keywords, word) {
        if listed(scan.table.functions, word) {
            scan.naming = Some(Class::Function);
        }
        return (len, Some(Class::Keyword));
    }
    if word == b"in" && scan.peek(len).is_ascii_whitespace() {
        return (len, Some(Class::Keyword));
    }
    if scan.naming.take().is_some() || (starts && !assigned && word != b"[" && word != b"[[") {
        return (len, Some(Class::Function));
    }
    let number = word.iter().all(u8::is_ascii_digit);
    let flag = word.first() == Some(&b'-') && len > 1;
    (len, (number || flag).then_some(Class::Number))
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

pub(crate) fn yaml(scan: &mut Scan<'_>) -> Token {
    let byte = scan.peek(0);
    let rest = scan.rest();
    let spaced = scan.before().is_ascii_whitespace();
    if byte == b'#' && !spaced {
        return (1, None);
    }
    if matches!(byte, b'|' | b'>') && matches!(scan.last, b':' | b'-') {
        return block(scan);
    }
    if matches!(byte, b'"' | b'\'') && matches!(scan.last, b':' | b'-' | b'[' | b'{' | b',' | b'\n')
        || matches!(byte, b'"' | b'\'') && newline_before(scan)
    {
        let token = string(scan).unwrap_or((1, None));
        let key = scan.follows(token.0) == b':';
        let class = if key { Some(Class::Keyword) } else { token.1 };
        return (token.0, class);
    }
    if byte == b'#' {
        return (scan.line(), Some(Class::Comment));
    }
    if matches!(byte, b'&' | b'*' | b'!') && spaced {
        let len = (rest.iter().position(u8::is_ascii_whitespace)).unwrap_or(rest.len());
        return (len, Some(Class::Type));
    }
    if byte.is_ascii_whitespace()
        || b"-?:,[]{}".contains(&byte) && scan.peek(1) <= b' '
        || b"[]{},".contains(&byte)
    {
        return (1, None);
    }
    // A plain scalar, up to what ends it on its line.
    let text = rest.get(..scan.line()).unwrap_or_default();
    let ends = |at: usize| match text.get(at) {
        Some(b':') => text.get(at.saturating_add(1)).is_none_or(|b| *b <= b' '),
        Some(b'#') => at > 0 && text.get(at.wrapping_sub(1)) == Some(&b' '),
        Some(b',' | b']' | b'}') => !scan.open.is_empty(),
        _ => false,
    };
    let end = (0..text.len()).find(|&at| ends(at)).unwrap_or(text.len());
    let word = text.get(..end).unwrap_or_default().trim_ascii_end();
    let key = text.get(end) == Some(&b':');
    let number = word.first().is_some_and(u8::is_ascii_digit)
        && (word.iter()).all(|c| c.is_ascii_hexdigit() || b".:_+-xo".contains(c));
    let class = if key {
        Class::Keyword
    } else if listed(scan.table.constants, word) || number {
        Class::Number
    } else {
        Class::String
    };
    (word.len(), Some(class))
}

/// TOML: a table's header and a key are named as a type is.
pub(crate) fn toml(scan: &mut Scan<'_>) -> Token {
    let rest = scan.rest();
    let len = (rest.iter())
        .take(LOOK)
        .position(|b| !(wordy(*b) || *b == b'-'))
        .unwrap_or(0);
    if len > 0 {
        let header = scan.open.last() == Some(&b'[') && matches!(scan.follows(len), b']' | b'.');
        let key = matches!(scan.follows(len), b'=' | b'.')
            && (matches!(scan.last, b'{' | b',' | b'.') || newline_before(scan));
        if header || key {
            return (len, Some(Class::Type));
        }
    }
    code(scan)
}

/// The text after `|` or `>`: every line indented past the one that opened it.
fn block(scan: &mut Scan<'_>) -> Token {
    let before = scan.bytes.get(..scan.at).unwrap_or_default();
    let start = before
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |at| at.saturating_add(1));
    let outer = (before.get(start..).unwrap_or_default().iter())
        .take_while(|b| **b == b' ')
        .count();
    let rest = scan.rest();
    let mut at = line(rest).saturating_add(1);
    let mut end = line(rest);
    while let Some(next) = rest.get(at..).filter(|next| !next.is_empty()) {
        let len = line(next);
        let text = next.get(..len).unwrap_or_default();
        let indent = text.iter().take_while(|b| **b == b' ').count();
        if indent <= outer && indent < len {
            break;
        }
        at = at.saturating_add(len).saturating_add(1);
        if indent < len {
            end = at.saturating_sub(1);
        }
    }
    (end, Some(Class::String))
}

/// Markup: nothing between the tags is read, so no apostrophe opens a string.
pub(crate) fn html(scan: &mut Scan<'_>) -> Token {
    let byte = scan.peek(0);
    let rest = scan.rest();
    if scan.inside == 0 {
        if let Some(token) = comment(scan) {
            return token;
        }
        if byte == b'<' {
            let skip = if matches!(scan.peek(1), b'/' | b'!') {
                2
            } else {
                1
            };
            let name = word_len(rest.get(skip..).unwrap_or_default());
            if name > 0 {
                scan.inside = 2;
                return (skip, None);
            }
        }
        let len = (rest.iter().skip(1).position(|b| *b == b'<')).map_or(rest.len(), |at| at + 1);
        return (len, None);
    }
    if scan.inside == 2 {
        scan.inside = 1;
        return (word_len(rest), Some(Class::Keyword));
    }
    match byte {
        b'>' => {
            scan.inside = 0;
            (1, None)
        }
        b'"' | b'\'' => string(scan).unwrap_or((1, None)),
        _ if wordy(byte) => {
            let len = (rest.iter())
                .position(|b| !(wordy(*b) || matches!(b, b'-' | b':')))
                .unwrap_or(rest.len());
            let attribute = scan.last != b'=';
            (len, attribute.then_some(Class::Function))
        }
        _ => (1, None),
    }
}

/// CSS: `inside` counts the open blocks.
pub(crate) fn css(scan: &mut Scan<'_>) -> Token {
    let byte = scan.peek(0);
    let rest = scan.rest();
    if let Some(token) = comment(scan).or_else(|| string(scan)) {
        return token;
    }
    let name = |bytes: &[u8]| {
        (bytes.iter())
            .position(|b| !(wordy(*b) || *b == b'-'))
            .unwrap_or(bytes.len())
    };
    match byte {
        b'{' => scan.inside = scan.inside.saturating_add(1),
        b'}' => scan.inside = scan.inside.saturating_sub(1),
        b'@' => {
            let len = name(rest.get(1..).unwrap_or_default());
            return (len.saturating_add(1), Some(Class::Keyword));
        }
        b'#' => {
            let len = name(rest.get(1..).unwrap_or_default());
            let colour =
                scan.last == b':' || scan.word_before.first().is_some_and(u8::is_ascii_digit);
            return (len.saturating_add(1), colour.then_some(Class::Number));
        }
        _ if byte.is_ascii_digit() => {
            let len = number(rest);
            let percent = usize::from(rest.get(len) == Some(&b'%'));
            return (len.saturating_add(percent), Some(Class::Number));
        }
        _ if wordy(byte) || byte == b'-' => {
            let len = name(rest);
            let call = rest.get(len) == Some(&b'(');
            let selector = scan.inside == 0 && !matches!(scan.before(), b'.' | b':' | b'(');
            let class = if call {
                Some(Class::Function)
            } else {
                selector.then_some(Class::Keyword)
            };
            return (len, class);
        }
        _ => {}
    }
    (1, None)
}

/// One token of Markdown: a heading, a fence, code, or a link's address.
pub(crate) fn markdown(scan: &mut Scan<'_>) -> Token {
    let rest = scan.rest();
    let start = scan.before() == b'\n';
    if start && (rest.starts_with(b"```") || rest.starts_with(b"~~~")) {
        let fence: &'static [u8] = if rest.starts_with(b"`") {
            b"\n```"
        } else {
            b"\n~~~"
        };
        let len = scan.find(3, fence).unwrap_or(rest.len());
        (len, Some(Class::String))
    } else if start && rest.starts_with(b"#") {
        (scan.line(), Some(Class::Keyword))
    } else if rest.starts_with(b"`") {
        let after = rest.iter().skip(1).take(LOOK).take_while(|b| **b != b'\n');
        match after.clone().position(|b| *b == b'`') {
            Some(at) => (at.saturating_add(2), Some(Class::String)),
            None => (1, None),
        }
    } else if rest.starts_with(b"](") {
        let to = (rest.iter().skip(2).take(LOOK)).position(|b| matches!(b, b')' | b'\n'));
        match to {
            Some(at) if at > 0 => {
                // The bracket and parenthesis, then the address next time.
                (at.saturating_add(2), Some(Class::Function))
            }
            _ => (2, None),
        }
    } else {
        (1, None)
    }
}
