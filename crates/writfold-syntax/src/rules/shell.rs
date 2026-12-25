//! What a shell adds: variables and here-documents.
use super::{comment, listed, mark, newline_before, string, word_len};
use crate::engine::{Class, LOOK, Scan, Token, line};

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
        let skip = if scan.peek(2) == b'-' { 3 } else { 2 };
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
