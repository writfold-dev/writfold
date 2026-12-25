//! What Rust, Python and the C family add.
use super::{blank_before, code, quoted, word, word_len};
use crate::engine::{Class, LOOK, Scan, Token, wordy};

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
