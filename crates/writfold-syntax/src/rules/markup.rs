//! What the languages of documents and settings add.
use super::{code, comment, listed, newline_before, number, string, word_len};
use crate::engine::{Class, LOOK, Scan, Token, line, wordy};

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
        let len = (rest.iter().skip(1).position(|b| *b == b'<'))
            .map_or(rest.len(), |at| at.saturating_add(1));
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
