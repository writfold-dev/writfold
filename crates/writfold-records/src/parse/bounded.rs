//! Bounded checks of the hand-written decoders (#104): for any valid UTF-8
//! bytes up to the stated length, no panic and no overflow, and each decoder's
//! structural postcondition holds. "Checked up to this", not proved for all
//! sizes. `serde_json` is trusted and not checked by Kani.
use crate::layout::{first_segment, is_checkpoint_rest, is_month, split_run_path, stem};
use crate::parse::lines::{field_line, ticket, unmerged};
use crate::parse::mention::body_start;
use writfold_sources::citations::{iter_cite_tokens, parse_range};
use writfold_sources::defs::lex::Cursor;

/// Longest UTF-8 input Kani checks for the span cursor step.
#[cfg(kani)]
const SHORT_BYTES: usize = 6;

/// Longest UTF-8 input Kani checks for month-folder validation (`YYYY-MM`).
#[cfg(kani)]
const MONTH_BYTES: usize = 8;

/// Longest UTF-8 input Kani checks for run-path splitting (`runs/a/b`).
#[cfg(kani)]
const PATH_BYTES: usize = 8;

/// Line range postcondition: no panic/overflow and `first <= last`.
pub fn check_line_range(text: &str) -> Result<(), &'static str> {
    if let Ok(range) = parse_range(text)
        && range.first() > range.last()
    {
        return Err("line range had first > last");
    }
    Ok(())
}

/// Front-matter split postcondition: no panic/overflow and one-based lines.
pub fn check_frontmatter_split(text: &str) -> Result<(), &'static str> {
    if body_start(text) < 1 {
        return Err("body_start returned 0");
    }
    if field_line(text, "id") < 1 {
        return Err("field_line returned 0");
    }
    Ok(())
}

/// Citation token scanner postcondition: spans stay inside `text` on UTF-8
/// boundaries, advance monotonically, and report one-based line numbers.
pub fn check_cite_tokens(text: &str) -> Result<(), &'static str> {
    let mut prev_end = 0usize;
    for token in iter_cite_tokens(text) {
        let span = token.span();
        if span.start < prev_end || span.start > span.end || span.end > text.len() {
            return Err("citation token span out of order or out of bounds");
        }
        if !text.is_char_boundary(span.start) || !text.is_char_boundary(span.end) {
            return Err("citation token span not on a UTF-8 boundary");
        }
        if token.line_no() < 1 {
            return Err("citation token line_no was 0");
        }
        prev_end = span.end;
    }
    Ok(())
}

/// Span reader (`defs::lex::Cursor::bump`) step postcondition from any valid
/// UTF-8 boundary: advances strictly forward to a valid boundary, or stays at
/// the end when exhausted.
pub fn check_span_bump(text: &str, at: usize) -> Result<(), &'static str> {
    let mut cursor = Cursor::at(text, at);
    match cursor.bump() {
        Some(_) => {
            if cursor.pos <= at || cursor.pos > text.len() || !text.is_char_boundary(cursor.pos) {
                return Err("bump failed to advance to a UTF-8 boundary");
            }
        }
        None => {
            if cursor.pos != at {
                return Err("bump moved past end");
            }
        }
    }
    Ok(())
}

/// Full span reader (`defs::lex::Cursor`) check for default tests.
#[cfg(test)]
pub fn check_span_reader(text: &str, at: usize) -> Result<(), &'static str> {
    check_span_bump(text, at)?;
    let mut cursor = Cursor::at(text, at);
    let end = cursor.line_end();
    if end < at || end > text.len() || !text.is_char_boundary(end) {
        return Err("line_end moved backward or off a UTF-8 boundary");
    }
    cursor.blank();
    if cursor.pos < at || cursor.pos > text.len() || !text.is_char_boundary(cursor.pos) {
        return Err("blank moved backward or off a UTF-8 boundary");
    }
    let after_blank = cursor.pos;
    cursor.space();
    if cursor.pos < after_blank || cursor.pos > text.len() || !text.is_char_boundary(cursor.pos) {
        return Err("space moved backward or off a UTF-8 boundary");
    }
    Ok(())
}

/// Month-folder validator postcondition: true implies length 7 (`YYYY-MM`).
pub fn check_is_month(text: &str) -> Result<(), &'static str> {
    if is_month(text) && text.len() != 7 {
        return Err("is_month accepted non-7-byte text");
    }
    Ok(())
}

/// Run-path splitter postcondition: returned slices are prefixed and non-empty.
pub fn check_split_run_path(text: &str) -> Result<(), &'static str> {
    if let Some(rp) = split_run_path(text)
        && (!rp.dir.starts_with("runs/") || rp.id.is_empty() || rp.rest.is_empty())
    {
        return Err("split_run_path returned an empty or unprefixed part");
    }
    Ok(())
}

/// Pure byte/ASCII run-path, month, checkpoint, stem, and segment decoders.
#[cfg(test)]
pub fn check_run_path(text: &str) -> Result<(), &'static str> {
    check_is_month(text)?;
    check_split_run_path(text)?;
    let _ = is_checkpoint_rest(text);
    let _ = first_segment(text);
    let s = stem(text);
    if s.len() > text.len() {
        return Err("stem longer than path");
    }
    Ok(())
}

/// Unmerged Git conflict marker scanner postcondition: no panic/overflow and
/// one-based line number when found.
#[cfg(test)]
pub fn check_unmerged(text: &str) -> Result<(), &'static str> {
    if let Some(line) = unmerged(text)
        && line < 1
    {
        return Err("unmerged returned line 0");
    }
    Ok(())
}

/// Run-path, month, and ticket decoder postcondition (default tests).
#[cfg(test)]
pub fn check_run_path_and_ticket(text: &str) -> Result<(), &'static str> {
    check_run_path(text)?;
    if let Some(id) = ticket(text) {
        let Some((head, tail)) = id.split_once('-') else {
            return Err("ticket had no dash");
        };
        if head.is_empty()
            || !head.bytes().all(|b| b.is_ascii_uppercase())
            || tail.is_empty()
            || !tail.bytes().all(|b| b.is_ascii_digit())
        {
            return Err("ticket was not UPPER-DIGITS");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_short(alphabet: &[char], max_len: usize) -> Vec<String> {
        let mut texts = vec![String::new()];
        let mut frontier = vec![String::new()];
        for _ in 0..max_len {
            let mut next = Vec::new();
            for text in &frontier {
                for &ch in alphabet {
                    let mut s = text.clone();
                    s.push(ch);
                    next.push(s);
                }
            }
            texts.extend(next.iter().cloned());
            frontier = next;
        }
        texts
    }

    #[test]
    fn exhaustive_short_decoders_never_panic_or_violate_postconditions() {
        for text in every_short(&['0', '1', '-', 'a', 'é'], 5) {
            assert_eq!(check_line_range(&text), Ok(()), "line_range on {text:?}");
        }
        for text in every_short(&['-', '\n', ':', 'i', 'd', ' '], 5) {
            assert_eq!(
                check_frontmatter_split(&text),
                Ok(()),
                "frontmatter on {text:?}"
            );
        }
        for text in every_short(&['⟦', '⟧', 'c', 'i', 't', 'e', '\n'], 4) {
            assert_eq!(check_cite_tokens(&text), Ok(()), "cite_tokens on {text:?}");
        }
        for text in every_short(&[' ', '\t', '#', '\r', '\n', 'a', 'é'], 4) {
            for (at, _) in text.char_indices() {
                assert_eq!(
                    check_span_reader(&text, at),
                    Ok(()),
                    "cursor on {text:?}@{at}"
                );
            }
            assert_eq!(
                check_span_reader(&text, text.len()),
                Ok(()),
                "cursor at end on {text:?}"
            );
        }
        for text in every_short(&['r', 'u', 'n', 's', '/', '-', '0', '1', 'A'], 4) {
            assert_eq!(
                check_run_path_and_ticket(&text),
                Ok(()),
                "run_path/ticket on {text:?}"
            );
        }
    }

    #[test]
    fn corpus_decoders_handle_edge_cases_without_panic() {
        let samples = [
            "",
            "---",
            "---\n---\n",
            "---\nid: a\n---\n⟦cite kind=code repo=r rev=abcdef0 path=a.rs L=1-2⟧",
            "⟦cite",
            "⟦cite ⟦cite kind=web⟧",
            "runs/2026-12/run-20261229-a/manifest.json",
            "runs/2026-13/a/b",
            "run-20261231",
            "run-20260000",
            "run-20261232",
            "ev:a/b-1. sig:x-1.",
            "kind:service#edge:a->b",
            "v2.01234567.89abcdef.0.01234567",
            "https://example.com:443/org/repo.git/",
        ];
        for text in samples {
            assert_eq!(check_line_range(text), Ok(()));
            assert_eq!(check_frontmatter_split(text), Ok(()));
            assert_eq!(check_cite_tokens(text), Ok(()));
            assert_eq!(check_unmerged(text), Ok(()));
            assert_eq!(check_run_path_and_ticket(text), Ok(()));
            let _ = crate::parse::cite::tokens(text);
            let _ = crate::parse::cite::locator(text, 1);
            let _ = crate::parse::vref::parse(text);
            let _ = crate::parse::mention::scan(text, 1);
            let _ = crate::parse::sections(text);
            let _ = crate::parse::unmerged(text);
            let _ = crate::cursor::Cursor::parse(text);
            let _ = crate::repo_url::key(text);
            let _ = crate::layout::classify(text);
            let _ = crate::layout::run_month(text);
        }
    }

    #[test]
    fn negative_postconditions_reject_bad_outputs() {
        // Reversed line range is rejected by parse_range.
        assert!(parse_range("5-3").is_err());
        // Zero line number is rejected by parse_range.
        assert!(parse_range("0-1").is_err());
        // Invalid month is rejected by is_month.
        assert!(!is_month("2026-00"));
        assert!(!is_month("2026-13"));
        // Invalid ticket without digits is rejected.
        assert!(ticket("ABC-").is_none());
        // Span reader from an out-of-range offset reports an error in the check.
        assert!(check_span_reader("ab", 5).is_err());
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(10)]
    fn is_month_short() {
        let bytes: [u8; MONTH_BYTES] = kani::any();
        let used: usize = kani::any();
        kani::assume(used <= MONTH_BYTES);
        let Some(Ok(text)) = bytes.get(..used).map(std::str::from_utf8) else {
            return;
        };
        assert!(check_is_month(text).is_ok());
    }

    #[kani::proof]
    #[kani::unwind(8)]
    fn span_cursor_bump_short() {
        let bytes: [u8; SHORT_BYTES] = kani::any();
        let used: usize = kani::any();
        kani::assume(used <= SHORT_BYTES);
        let Some(Ok(text)) = bytes.get(..used).map(std::str::from_utf8) else {
            return;
        };
        let at: usize = kani::any();
        kani::assume(at <= used && text.is_char_boundary(at));
        assert!(check_span_bump(text, at).is_ok());
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn split_run_path_short() {
        let bytes: [u8; PATH_BYTES] = kani::any();
        let used: usize = kani::any();
        kani::assume(used <= PATH_BYTES);
        let Some(Ok(text)) = bytes.get(..used).map(std::str::from_utf8) else {
            return;
        };
        assert!(check_split_run_path(text).is_ok());
    }
}
