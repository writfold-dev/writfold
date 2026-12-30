//! Lexer and independent `tiles` verifier for `.vocab` files (#1815).
use super::ast::{Comment, Diag, TokVal, Token};
pub use super::tiles::tiles;
use super::words::{is_backtick_name, is_forbidden_char};
use writfold_sources::diag::Span;

const SYMBOLS: [&str; 22] = [
    "<=>", "!in", "->", "&&", "||", "=>", "!=", "<=", "=<", ">=", "..", "{", "}", "(", ")", ":",
    ",", "|", "?", ".", "+", "&",
];
const SINGLE_SYMS: [&str; 6] = ["=", "<", ">", "!", "~", "^"];

/// Check for bare CR, forbidden control characters, and Unicode line separators
/// across the whole file before tokenization.
pub(super) fn check_line_discipline(src: &str) -> Result<(), Diag> {
    let bytes = src.as_bytes();
    for (idx, ch) in src.char_indices() {
        if ch == '\r' {
            if bytes.get(idx.saturating_add(1)) != Some(&b'\n') {
                return Err(Diag::new(
                    "syntax.escape",
                    Span::new(idx, idx.saturating_add(1)),
                    "bare carriage return is refused in `.vocab` files",
                    "bare CR",
                )
                .with_help("use LF (`\\n`) or CRLF (`\\r\\n`) line endings"));
            }
        } else if is_forbidden_char(ch) {
            return Err(Diag::new(
                "syntax.escape",
                Span::new(idx, idx.saturating_add(ch.len_utf8())),
                format!(
                    "disallowed control or line separator U+{:04X}",
                    u32::from(ch)
                ),
                "disallowed character",
            )
            .with_help("remove control characters and Unicode line separators"));
        }
    }
    Ok(())
}

pub(super) fn match_symbol(rest: &str) -> Option<&'static str> {
    SYMBOLS
        .iter()
        .chain(SINGLE_SYMS.iter())
        .find(|&&sym| rest.starts_with(sym))
        .copied()
}

pub(super) fn scan_text(src: &str, start: usize) -> Result<(String, usize), Diag> {
    let mut i = start.saturating_add(1);
    let mut out = String::new();
    let bytes = src.as_bytes();
    while i < bytes.len() {
        let rest = src.get(i..).unwrap_or("");
        let Some(ch) = rest.chars().next() else {
            break;
        };
        match ch {
            '"' => return Ok((out, i.saturating_add(1))),
            '\n' | '\r' => {
                return Err(Diag::new(
                    "syntax.text",
                    Span::new(start, i),
                    "unterminated string literal",
                    "string does not close on this line",
                )
                .with_help("close the string with `\"` on the same line"));
            }
            '\t' => {
                return Err(Diag::new(
                    "syntax.escape",
                    Span::new(i, i.saturating_add(1)),
                    "raw tab is refused inside a string literal",
                    "raw tab",
                )
                .with_help("write `\\t` instead of a literal tab"));
            }
            '\\' => {
                let (decoded, next) = scan_escape(src, i)?;
                out.push(decoded);
                i = next;
            }
            c => {
                out.push(c);
                i = i.saturating_add(c.len_utf8());
            }
        }
    }
    Err(Diag::new(
        "syntax.text",
        Span::new(start, bytes.len()),
        "unterminated string literal",
        "missing closing `\"`",
    ))
}

fn scan_escape(src: &str, at: usize) -> Result<(char, usize), Diag> {
    let next = at.saturating_add(1);
    let Some(esc) = src.get(next..).and_then(|s| s.chars().next()) else {
        return Err(Diag::new(
            "syntax.escape",
            Span::new(at, next),
            "incomplete escape sequence",
            "dangling backslash",
        ));
    };
    match esc {
        '\\' => Ok(('\\', next.saturating_add(1))),
        '"' => Ok(('"', next.saturating_add(1))),
        'n' => Ok(('\n', next.saturating_add(1))),
        't' => Ok(('\t', next.saturating_add(1))),
        'u' => scan_unicode_escape(src, at),
        _ => Err(Diag::new(
            "syntax.escape",
            Span::new(at, next.saturating_add(esc.len_utf8())),
            format!("unknown escape `\\{esc}`"),
            "invalid escape",
        )
        .with_help("allowed escapes are `\\\\`, `\\\"`, `\\n`, `\\t`, and `\\u{...}`")),
    }
}

fn scan_unicode_escape(src: &str, at: usize) -> Result<(char, usize), Diag> {
    let brace = at.saturating_add(2);
    if src.as_bytes().get(brace) != Some(&b'{') {
        return Err(Diag::new(
            "syntax.escape",
            Span::new(at, brace),
            "expected `{` after `\\u`",
            "expected `{`",
        ));
    }
    let hex_start = brace.saturating_add(1);
    let rest = src.get(hex_start..).unwrap_or("");
    let Some(close_rel) = rest.find('}') else {
        return Err(Diag::new(
            "syntax.escape",
            Span::new(at, src.len()),
            "unclosed unicode escape",
            "missing `}`",
        ));
    };
    let hex = rest.get(..close_rel).unwrap_or("");
    let end = hex_start.saturating_add(close_rel).saturating_add(1);
    if hex.is_empty() || hex.len() > 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Diag::new(
            "syntax.escape",
            Span::new(at, end),
            "invalid hex digits in unicode escape",
            "invalid unicode escape",
        ));
    }
    let code = u32::from_str_radix(hex, 16).ok().and_then(char::from_u32);
    match code {
        Some(c) => Ok((c, end)),
        None => Err(Diag::new(
            "syntax.escape",
            Span::new(at, end),
            "unicode escape is not a valid scalar value",
            "invalid scalar",
        )),
    }
}

fn scan_backtick(src: &str, start: usize) -> Result<(String, usize), Diag> {
    let inner_start = start.saturating_add(1);
    let rest = src.get(inner_start..).unwrap_or("");
    let Some(close_rel) = rest.find('`') else {
        return Err(Diag::new(
            "syntax.name",
            Span::new(start, src.len()),
            "unterminated backtick name",
            "missing closing `` ` ``",
        ));
    };
    let name = rest.get(..close_rel).unwrap_or("");
    let end = inner_start.saturating_add(close_rel).saturating_add(1);
    if !is_backtick_name(name) {
        return Err(Diag::new(
            "syntax.name",
            Span::new(start, end),
            format!("invalid backtick name `{name}`"),
            "invalid name",
        )
        .with_help("use letters, digits, `_`, `.`, `/`, or `-` inside backticks"));
    }
    Ok((name.to_owned(), end))
}

fn scan_word(src: &str, start: usize) -> usize {
    let bytes = src.as_bytes();
    let mut i = start;
    while let Some(&b) = bytes.get(i) {
        if b.is_ascii_alphanumeric() || b == b'_' {
            i = i.saturating_add(1);
        } else if b == b'-' {
            let next = bytes.get(i.saturating_add(1)).copied();
            if next.is_some_and(|n| n.is_ascii_alphanumeric() || n == b'_') {
                i = i.saturating_add(1);
            } else {
                break;
            }
        } else if b == b'/' {
            let next = bytes.get(i.saturating_add(1)).copied();
            if next.is_some_and(|n| n.is_ascii_alphabetic() || n == b'_') {
                i = i.saturating_add(1);
            } else {
                break;
            }
        } else {
            break;
        }
    }
    i
}

fn scan_int(src: &str, start: usize) -> Result<(i64, usize), Diag> {
    let bytes = src.as_bytes();
    let mut i = start;
    if bytes.get(i) == Some(&b'-') {
        i = i.saturating_add(1);
    }
    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
        i = i.saturating_add(1);
    }
    // Refuse `5-3` (no binary minus operator in `.vocab`).
    if bytes.get(i) == Some(&b'-')
        && bytes
            .get(i.saturating_add(1))
            .is_some_and(u8::is_ascii_digit)
    {
        return Err(Diag::new(
            "syntax.expected",
            Span::new(start, i.saturating_add(2)),
            "subtraction is not supported in `.vocab`",
            "unexpected `-` after integer",
        ));
    }
    let slice = src.get(start..i).unwrap_or("");
    let val = slice.parse::<i64>().map_err(|_| {
        Diag::new(
            "key.range",
            Span::new(start, i),
            format!("integer `{slice}` does not fit in 64 bits"),
            "integer out of range",
        )
    })?;
    Ok((val, i))
}

/// Lex `src` into tokens and preserved comments.
pub fn lex(src: &str) -> Result<(Vec<Token>, Vec<Comment>), Diag> {
    check_line_discipline(src)?;
    let mut tokens = Vec::new();
    let mut comments = Vec::new();
    let mut i = 0usize;
    while i < src.len() {
        i = lex_one(src, i, &mut tokens, &mut comments)?;
    }
    Ok((tokens, comments))
}

fn lex_one(
    src: &str,
    i: usize,
    tokens: &mut Vec<Token>,
    comments: &mut Vec<Comment>,
) -> Result<usize, Diag> {
    let bytes = src.as_bytes();
    let rest = src.get(i..).unwrap_or("");
    let b = bytes.get(i).copied().unwrap_or(0);
    if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
        return Ok(i.saturating_add(1));
    }
    if rest.starts_with("--") || rest.starts_with("//") {
        let end = rest
            .find('\n')
            .map_or(bytes.len(), |rel| i.saturating_add(rel));
        let text = src.get(i..end).unwrap_or("").trim_end_matches('\r');
        comments.push(Comment {
            span: Span::new(i, end),
            text: text.to_owned(),
        });
        return Ok(end);
    }
    if b == b'"' {
        return push_scanned(tokens, i, scan_text(src, i)?, TokVal::Text);
    }
    if b == b'`' {
        return push_scanned(tokens, i, scan_backtick(src, i)?, TokVal::Backtick);
    }
    if b == b'=' && bytes.get(i.saturating_add(1)) == Some(&b'=') {
        return Err(Diag::new(
            "word.equals",
            Span::new(i, i.saturating_add(2)),
            "one `=` compares",
            "use `=`, not `==`",
        )
        .with_help("s.env = d.env"));
    }
    if b.is_ascii_digit()
        || (b == b'-'
            && bytes
                .get(i.saturating_add(1))
                .is_some_and(u8::is_ascii_digit))
    {
        return push_scanned(tokens, i, scan_int(src, i)?, TokVal::Int);
    }
    if b.is_ascii_alphabetic() || b == b'_' {
        let end = scan_word(src, i);
        let word = src.get(i..end).unwrap_or("").to_owned();
        return push_scanned(tokens, i, (word, end), TokVal::Word);
    }
    if let Some(sym) = match_symbol(rest) {
        let end = i.saturating_add(sym.len());
        return push_scanned(tokens, i, (sym, end), TokVal::Sym);
    }
    let ch_len = rest.chars().next().map_or(1, char::len_utf8);
    let end = i.saturating_add(ch_len);
    Err(Diag::new(
        "syntax.token",
        Span::new(i, end),
        format!("unexpected character `{}`", src.get(i..end).unwrap_or("")),
        "unexpected token",
    ))
}

fn push_scanned<T>(
    tokens: &mut Vec<Token>,
    start: usize,
    (val, end): (T, usize),
    wrap: fn(T) -> TokVal,
) -> Result<usize, Diag> {
    tokens.push(Token {
        val: wrap(val),
        span: Span::new(start, end),
    });
    Ok(end)
}
