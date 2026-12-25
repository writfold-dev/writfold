//! What JavaScript and TypeScript add: templates, regular expressions, tags.
use super::{code, comment, mark, word_len};
use crate::engine::{Class, LOOK, Scan, Token, line, wordy};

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
