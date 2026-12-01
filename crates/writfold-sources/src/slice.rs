//! Non-panicking views of a string by byte offset. Every caller passes offsets
//! it took from the same string at a character boundary, so each helper
//! returns the same text a direct slice would; an offset that is out of range
//! or inside a character yields the empty string instead of a panic.

/// The text from `start` to the end.
pub(crate) fn from(text: &str, start: usize) -> &str {
    text.get(start..).unwrap_or_default()
}

/// The text from the beginning to `end`.
pub(crate) fn to(text: &str, end: usize) -> &str {
    text.get(..end).unwrap_or_default()
}

/// The text from `start` to `end`.
pub(crate) fn span(text: &str, start: usize, end: usize) -> &str {
    text.get(start..end).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{from, span, to};

    #[test]
    fn views_match_direct_slices_at_boundaries() {
        let text = "aé⟧b";
        for start in 0..=text.len() {
            if text.is_char_boundary(start) {
                assert_eq!(from(text, start), text.get(start..).unwrap_or("?"));
                assert_eq!(to(text, start), text.get(..start).unwrap_or("?"));
                for end in start..=text.len() {
                    if text.is_char_boundary(end) {
                        assert_eq!(span(text, start, end), text.get(start..end).unwrap_or("?"));
                    }
                }
            }
        }
        assert_eq!(from(text, 1), "é⟧b");
        assert_eq!(span(text, 1, 3), "é");
    }

    #[test]
    fn a_bad_offset_is_empty_not_a_panic() {
        let text = "é";
        assert_eq!(from(text, 1), "");
        assert_eq!(to(text, 1), "");
        assert_eq!(span(text, 0, 9), "");
        assert_eq!(span(text, 2, 1), "");
        assert_eq!(from(text, 9), "");
    }
}
