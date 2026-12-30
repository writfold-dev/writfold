//! Word tables and lexical predicates for the vocabulary language (#1815).
//! Kept in lockstep with `crates/writfold-syntax/src/words.rs`.

/// The 14 words of a formula: never a bare name.
pub const FORMULA_WORDS: [&str; 14] = [
    "all", "some", "no", "lone", "one", "disj", "and", "or", "not", "implies", "iff", "in", "true",
    "false",
];

/// The 6 type words: never a kind's name.
pub const TYPE_WORDS: [&str; 6] = ["text", "int", "bool", "null", "any", "ref"];

/// Whether `word` is one of the 14 reserved formula words.
pub fn is_formula_word(word: &str) -> bool {
    FORMULA_WORDS.contains(&word)
}

/// Whether `word` is one of the 6 reserved type words.
pub fn is_type_word(word: &str) -> bool {
    TYPE_WORDS.contains(&word)
}

/// Whether `seg` matches `Word ::= [A-Za-z_] [A-Za-z0-9_]* ( "-" [A-Za-z0-9_]+ )*`.
pub fn is_bare_word(seg: &str) -> bool {
    let bytes = seg.as_bytes();
    let Some(&first) = bytes.first() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return false;
    }
    let mut prev_hyphen = false;
    for &b in bytes.get(1..).unwrap_or(&[]) {
        if b == b'-' {
            if prev_hyphen {
                return false;
            }
            prev_hyphen = true;
        } else if b.is_ascii_alphanumeric() || b == b'_' {
            prev_hyphen = false;
        } else {
            return false;
        }
    }
    !prev_hyphen
}

/// Whether `name` can stand bare without backticks (`Word ( "/" Word )*`, not a formula word).
pub fn is_bare_name(name: &str) -> bool {
    if name.is_empty() || is_formula_word(name) {
        return false;
    }
    name.split('/').all(is_bare_word)
}

/// Whether `name` is valid inside backticks (`` [A-Za-z0-9_./-]+ ``).
pub fn is_backtick_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'/' | b'-'))
}

/// Format a name in canonical `.vocab` form (adding backticks only when needed).
pub fn format_name(name: &str) -> String {
    if is_bare_name(name) {
        name.to_owned()
    } else {
        format!("`{name}`")
    }
}

/// Format a string literal using the exact `.vocab` escape set (`\\ \" \n \t \u{…}`).
pub fn format_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().saturating_add(2));
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Reject bare CR, raw control characters (except LF and HT outside text/comments),
/// and Unicode line/paragraph separators U+2028 / U+2029 anywhere in the source.
pub fn is_forbidden_char(ch: char) -> bool {
    matches!(ch, '\u{2028}' | '\u{2029}') || (ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
}
