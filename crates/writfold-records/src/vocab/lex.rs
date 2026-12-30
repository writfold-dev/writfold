//! Lexer and independent `tiles` verifier for `.vocab` files (#1815).
use super::ast::{Comment, Diag, TokVal, Token, off};
use super::words::{is_backtick_name, is_bare_word, is_forbidden_char};
use writfold_core::diag::Span;

const SYMBOLS: [&str; 22] = [
    "<=>", "!in", "->", "&&", "||", "=>", "!=", "<=", "=<", ">=", "..", "{", "}", "(", ")", ":",
    ",", "|", "?", ".", "+", "&",
];
const SINGLE_SYMS: [&str; 6] = ["=", "<", ">", "!", "~", "^"];

/// Check for bare CR, forbidden control characters, and Unicode line separators
/// across the whole file before tokenization.
fn check_line_discipline(src: &str) -> Result<(), Diag> {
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

fn match_symbol(rest: &str) -> Option<&'static str> {
    SYMBOLS
        .iter()
        .chain(SINGLE_SYMS.iter())
        .find(|&&sym| rest.starts_with(sym))
        .copied()
}

fn scan_text(src: &str, start: usize) -> Result<(String, usize), Diag> {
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
    let bytes = src.as_bytes();
    let mut tokens = Vec::new();
    let mut comments = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let rest = src.get(i..).unwrap_or("");
        let b = bytes.get(i).copied().unwrap_or(0);
        if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
            i = i.saturating_add(1);
        } else if rest.starts_with("--") || rest.starts_with("//") {
            let end = rest
                .find('\n')
                .map_or(bytes.len(), |rel| i.saturating_add(rel));
            let text = src.get(i..end).unwrap_or("").trim_end_matches('\r');
            comments.push(Comment {
                span: Span::new(i, end),
                text: text.to_owned(),
            });
            i = end;
        } else if b == b'"' {
            let (val, end) = scan_text(src, i)?;
            tokens.push(Token {
                val: TokVal::Text(val),
                span: Span::new(i, end),
            });
            i = end;
        } else if b == b'`' {
            let (val, end) = scan_backtick(src, i)?;
            tokens.push(Token {
                val: TokVal::Backtick(val),
                span: Span::new(i, end),
            });
            i = end;
        } else if b == b'=' && bytes.get(i.saturating_add(1)) == Some(&b'=') {
            return Err(Diag::new(
                "word.equals",
                Span::new(i, i.saturating_add(2)),
                "one `=` compares",
                "use `=`, not `==`",
            )
            .with_help("s.env = d.env"));
        } else if b.is_ascii_digit()
            || (b == b'-'
                && bytes
                    .get(i.saturating_add(1))
                    .is_some_and(u8::is_ascii_digit))
        {
            let (val, end) = scan_int(src, i)?;
            tokens.push(Token {
                val: TokVal::Int(val),
                span: Span::new(i, end),
            });
            i = end;
        } else if b.is_ascii_alphabetic() || b == b'_' {
            let end = scan_word(src, i);
            let word = src.get(i..end).unwrap_or("").to_owned();
            tokens.push(Token {
                val: TokVal::Word(word),
                span: Span::new(i, end),
            });
            i = end;
        } else if let Some(sym) = match_symbol(rest) {
            let end = i.saturating_add(sym.len());
            tokens.push(Token {
                val: TokVal::Sym(sym),
                span: Span::new(i, end),
            });
            i = end;
        } else {
            let ch_len = rest.chars().next().map_or(1, char::len_utf8);
            let end = i.saturating_add(ch_len);
            return Err(Diag::new(
                "syntax.token",
                Span::new(i, end),
                format!("unexpected character `{}`", src.get(i..end).unwrap_or("")),
                "unexpected token",
            ));
        }
    }
    Ok((tokens, comments))
}

/// Independent verifier (`tiles`, step 2): verifies that every gap between token
/// spans contains ONLY whitespace or single-line `--`/`//` comments, and every
/// token's slice satisfies its own lexical rule independently of the lexer.
pub fn tiles(src: &str, tokens: &[Token]) -> Result<(), Diag> {
    check_line_discipline(src)?;
    let mut cursor = 0usize;
    for tok in tokens {
        let s = off(tok.span.start);
        let e = off(tok.span.end);
        if s < cursor || e > src.len() || s >= e {
            return Err(Diag::new(
                "reader.tiles",
                tok.span,
                "token spans do not tile the source",
                "invalid span",
            ));
        }
        verify_gap(src, cursor, s)?;
        verify_token_slice(src, tok)?;
        cursor = e;
    }
    verify_gap(src, cursor, src.len())
}

fn verify_gap(src: &str, start: usize, end: usize) -> Result<(), Diag> {
    let gap = src.get(start..end).unwrap_or("");
    let bytes = gap.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes.get(i).copied().unwrap_or(0);
        if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
            i = i.saturating_add(1);
        } else if gap
            .get(i..)
            .is_some_and(|r| r.starts_with("--") || r.starts_with("//"))
        {
            let line_end = gap
                .get(i..)
                .and_then(|r| r.find('\n'))
                .map_or(bytes.len(), |rel| i.saturating_add(rel));
            if gap
                .get(i..line_end)
                .is_some_and(|c| c.contains('\u{2028}') || c.contains('\u{2029}'))
            {
                return Err(Diag::new(
                    "reader.tiles",
                    Span::new(start.saturating_add(i), start.saturating_add(line_end)),
                    "comment holds forbidden line separator",
                    "bad comment",
                ));
            }
            i = line_end;
        } else {
            return Err(Diag::new(
                "reader.tiles",
                Span::new(start.saturating_add(i), end),
                "non-trivia bytes skipped between tokens",
                "unlexed bytes",
            ));
        }
    }
    Ok(())
}

fn verify_token_slice(src: &str, tok: &Token) -> Result<(), Diag> {
    let s = off(tok.span.start);
    let e = off(tok.span.end);
    let raw = src.get(s..e).unwrap_or("");
    let ok = match &tok.val {
        TokVal::Word(w) => raw == w && raw.split('/').all(is_bare_word),
        TokVal::Backtick(name) => {
            raw.starts_with('`')
                && raw.ends_with('`')
                && raw.len() >= 3
                && raw.get(1..raw.len().saturating_sub(1)) == Some(name.as_str())
                && is_backtick_name(name)
        }
        TokVal::Int(n) => raw.parse::<i64>().ok() == Some(*n),
        TokVal::Text(expected) => {
            raw.starts_with('"')
                && raw.ends_with('"')
                && !raw.contains('\n')
                && !raw.contains('\r')
                && scan_text(src, s)
                    .ok()
                    .is_some_and(|(dec, end)| dec == *expected && end == e)
        }
        TokVal::Sym(sym) => raw == *sym && match_symbol(src.get(s..).unwrap_or("")) == Some(*sym),
    };
    if ok {
        Ok(())
    } else {
        Err(Diag::new(
            "reader.tiles",
            tok.span,
            "token slice disagrees with token value",
            "tile mismatch",
        ))
    }
}
