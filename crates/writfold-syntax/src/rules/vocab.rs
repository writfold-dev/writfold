//! The vocabulary language: a name with hyphens is one word, a name before
//! `:` is a key, and a name after the word that declares it is what it
//! declares.
use super::{comment, listed, number, string};
use crate::engine::{Class, Scan, Token, wordy};

/// The bytes of a name: words joined by a single `-` or `/`.
fn name(bytes: &[u8]) -> usize {
    let part = |at: usize| bytes.get(at).is_some_and(|byte| wordy(*byte));
    let mut at = 0_usize;
    while part(at) || (matches!(bytes.get(at), Some(b'-' | b'/')) && part(at.saturating_add(1))) {
        at = at.saturating_add(1);
    }
    at
}

fn word(scan: &mut Scan<'_>, len: usize) -> Token {
    let word = scan.rest().get(..len).unwrap_or_default();
    let after = scan.follows(len);
    let naming = scan.naming.take();
    let table = scan.table;
    let key = after == b':' || after == b'?';
    let class = if let (Some(class), false) = (naming, key) {
        Some(class)
    } else if key {
        Some(Class::Variable)
    } else if listed(table.keywords, word) {
        scan.naming = listed(table.names, word).then_some(Class::Type);
        Some(Class::Keyword)
    } else if listed(table.types, word) {
        Some(Class::Type)
    } else {
        listed(table.constants, word).then_some(Class::Number)
    };
    (len, class)
}

pub(crate) fn vocab(scan: &mut Scan<'_>) -> Token {
    if let Some(token) = comment(scan).or_else(|| string(scan)) {
        return token;
    }
    let rest = scan.rest();
    let first = scan.peek(0);
    // A name in backticks is never a word of the language.
    if first == b'`' {
        let inside = rest.get(1..).unwrap_or_default();
        let end = inside.iter().position(|byte| matches!(byte, b'`' | b'\n'));
        scan.naming = None;
        return (end.map_or(1, |at| at.saturating_add(2)), None);
    }
    if first.is_ascii_digit() {
        return (number(rest), Some(Class::Number));
    }
    if wordy(first) {
        let len = name(rest);
        return word(scan, len);
    }
    let operator = scan.table.operators.as_bytes().contains(&first);
    (1, operator.then_some(Class::Keyword))
}
