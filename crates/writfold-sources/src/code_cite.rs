//! The citation tokens the KB and the crawler both build: a code citation
//! of committed lines, a source citation of a page, and the span digest of
//! the lines a citation pins. Pure: the Git reads and the clock stay with
//! the callers.
use crate::CodecError;
use crate::citations::{iter_cite_tokens, normalize_span};
use crate::instant;

/// Lines of one file to cite: a one-based inclusive range, or the lines a
/// half-open byte range touches.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Lines {
    Range(u32, u32),
    Bytes(u64, u64),
}

/// A span read at a commit: its line range, the file's blob and the span
/// digest of the cited lines.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Spanned {
    pub path: String,
    pub first: u32,
    pub last: u32,
    pub blob: String,
    pub span: String,
}

/// The one-based first and last line `lines` names in `bytes`. A byte
/// range covers the lines of its first and last byte (an empty range, the
/// line it sits on).
pub fn line_range(bytes: &[u8], lines: Lines) -> (usize, usize) {
    match lines {
        Lines::Range(a, b) => (
            usize::try_from(a).unwrap_or(usize::MAX),
            usize::try_from(b).unwrap_or(usize::MAX),
        ),
        Lines::Bytes(lo, hi) => {
            let at = |offset: u64| {
                let end = usize::try_from(offset)
                    .unwrap_or(usize::MAX)
                    .min(bytes.len());
                bytes
                    .get(..end)
                    .unwrap_or_default()
                    .iter()
                    .filter(|b| **b == b'\n')
                    .count()
                    .saturating_add(1)
            };
            (at(lo), at(hi.max(lo.saturating_add(1)).saturating_sub(1)))
        }
    }
}

/// The span of `lines` in the blob `bytes` of `path` (read at `at`, which
/// names the commit in a refusal).
pub fn span_of(
    path: &str,
    lines: Lines,
    blob: &str,
    bytes: &[u8],
    at: &str,
) -> Result<Spanned, CodecError> {
    let text = String::from_utf8_lossy(bytes);
    let all: Vec<&str> = text.lines().collect();
    let (a, b) = line_range(bytes, lines);
    let window = a
        .checked_sub(1)
        .filter(|_| b >= a)
        .and_then(|from| all.get(from..b))
        .ok_or_else(|| CodecError::malformed(format!("{path} has {} lines at {at}", all.len())))?;
    Ok(Spanned {
        path: path.to_owned(),
        first: u32::try_from(a).unwrap_or(u32::MAX),
        last: u32::try_from(b).unwrap_or(u32::MAX),
        blob: blob.to_owned(),
        span: normalize_span(window),
    })
}

/// A token value: bare, or double-quoted when it holds whitespace or is
/// empty. A quote or the closing bracket inside is refused.
fn value(key: &str, text: &str) -> Result<String, CodecError> {
    if text.contains(['"', '\u{27e7}']) || text.contains(['\n', '\r']) {
        return Err(CodecError::malformed(format!(
            "{key} holds a character a token cannot carry"
        )));
    }
    Ok(if text.is_empty() || text.contains(char::is_whitespace) {
        format!("\"{text}\"")
    } else {
        text.to_owned()
    })
}

/// A citation token from its fields in order, checked to parse back.
pub fn cite_token(fields: &[(&str, String)]) -> Result<String, CodecError> {
    let mut parts = Vec::new();
    for (key, text) in fields {
        parts.push(format!("{key}={}", value(key, text)?));
    }
    let token = format!("\u{27e6}cite {}\u{27e7}", parts.join(" "));
    let parsed = iter_cite_tokens(&token)
        .next()
        .and_then(|t| t.fields().ok().map(|_| t.complete()));
    if parsed != Some(true) {
        return Err(CodecError::malformed("the token does not parse back"));
    }
    Ok(token)
}

/// The fields of one code citation.
pub struct CodeFields<'a> {
    pub repo: &'a str,
    pub rev: &'a str,
    pub spanned: &'a Spanned,
    pub sym: Option<&'a str>,
    pub seen: &'a str,
    pub ttl: Option<&'a str>,
    pub url: &'a str,
    pub dirty: Option<&'a str>,
}

/// A code citation token in the field order the KB's tokens use
/// (`kind=code repo rev path L blob span [sym] seen [ttl] url [dirty]`),
/// checked to parse back.
pub fn code_token(f: &CodeFields<'_>) -> Result<String, CodecError> {
    let s = f.spanned;
    let mut fields = vec![
        ("kind", "code".to_owned()),
        ("repo", f.repo.to_owned()),
        ("rev", f.rev.to_owned()),
        ("path", s.path.clone()),
        ("L", format!("{}-{}", s.first, s.last)),
        ("blob", s.blob.clone()),
        ("span", s.span.clone()),
    ];
    fields.extend(f.sym.map(|v| ("sym", v.to_owned())));
    fields.push(("seen", f.seen.to_owned()));
    fields.extend(f.ttl.map(|v| ("ttl", v.to_owned())));
    fields.push(("url", f.url.to_owned()));
    fields.extend(f.dirty.map(|v| ("dirty", v.to_owned())));
    cite_token(&fields)
}

/// `seen=`: the instant, to the minute.
pub fn seen(now: i64) -> String {
    format!("{}Z", instant::stamp(now).get(..16).unwrap_or_default())
}

/// `seen=` from a record's `taken` (`YYYY-MM-DDTHH:MM:SSZ`), to the minute.
pub fn seen_of(taken: &str) -> Option<String> {
    instant::parse(taken).map(seen)
}

/// The source citation of a page: `kind url seen [ttl]`. `seen` is the time
/// the copy was fetched, never the run's clock.
pub fn source_token(
    kind: &str,
    url: &str,
    seen: &str,
    ttl: Option<&str>,
) -> Result<String, CodecError> {
    let mut fields = vec![
        ("kind", kind.to_owned()),
        ("url", url.to_owned()),
        ("seen", seen.to_owned()),
    ];
    fields.extend(ttl.map(|v| ("ttl", v.to_owned())));
    cite_token(&fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_ranges_cover_their_lines() {
        let text = b"one\ntwo\nthree\n";
        assert_eq!(line_range(text, Lines::Bytes(0, 3)), (1, 1));
        assert_eq!(line_range(text, Lines::Bytes(0, 8)), (1, 2));
        assert_eq!(line_range(text, Lines::Bytes(4, 14)), (2, 3));
        assert_eq!(line_range(text, Lines::Bytes(5, 5)), (2, 2));
        assert_eq!(line_range(text, Lines::Range(2, 3)), (2, 3));
    }

    #[test]
    fn a_span_is_the_digest_of_its_lines() {
        let got = span_of(
            "a.md",
            Lines::Range(2, 4),
            "b1",
            b"x\n  two \n\nthree\n",
            "c0",
        );
        assert_eq!(
            got.map(|s| s.span).ok(),
            Some(normalize_span(&["  two ", "", "three"]))
        );
        assert!(span_of("a.md", Lines::Range(5, 6), "b1", b"x\n", "c0").is_err());
    }

    #[test]
    fn tokens_round_trip_and_refuse_a_bracket() {
        let spanned = Spanned {
            path: "p.md".into(),
            first: 1,
            last: 2,
            blob: "ab".into(),
            span: "a b".into(),
        };
        let token = code_token(&CodeFields {
            repo: "r",
            rev: "c0",
            spanned: &spanned,
            sym: None,
            seen: "2026-12-19T09:14Z",
            ttl: Some("30d"),
            url: "u",
            dirty: None,
        });
        assert!(token.as_deref().is_ok_and(|t| t.contains("span=\"a b\"")));
        assert!(cite_token(&[("kind", "web".into()), ("url", "a\u{27e7}".into())]).is_err());
    }

    #[test]
    fn the_source_token_carries_the_fetch_time() {
        assert_eq!(
            seen_of("2026-12-19T09:14:33Z").as_deref(),
            Some("2026-12-19T09:14Z")
        );
        assert_eq!(
            source_token("web", "https://example.org/a", "2026-12-19T09:14Z", None)
                .ok()
                .as_deref(),
            Some("\u{27e6}cite kind=web url=https://example.org/a seen=2026-12-19T09:14Z\u{27e7}")
        );
    }
}
