//! Independent `tiles` verifier (step 2 of `#1815`): verifies that every gap
//! between token spans holds only whitespace or single-line comments, and every
//! token slice satisfies its lexical rule independently of the lexer.
use super::ast::{Diag, TokVal, Token, off};
use super::lex::{check_line_discipline, match_symbol, scan_text};
use super::words::{is_backtick_name, is_bare_word};
use writfold_sources::diag::Span;

/// Independent verifier (`tiles`, step 2).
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
