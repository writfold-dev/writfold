//! Syntax colouring (#1457): text and a language in, spans out.
//!
//! The spans say where a class of word stands. They never give text, so a
//! layout made without them is the layout made with them. What is promised,
//! for any text at all: spans are sorted, do not overlap, lie inside the
//! text and start and end on character boundaries. Past a bound, on a parse
//! that takes too long, or on a fault behind it, there are no spans.
//!
//! It is one small lexer ([`engine`]) with a table for each language and a
//! few rules of their own for the ones that need them: no grammar, no C, no
//! regular expression. It colours what it is sure of. A quote that does not
//! close ends with its line, and what may or may not be a regular expression
//! stays plain.
mod engine;
mod language;
mod rules;
mod tables;
pub mod words;

pub use engine::{Class, Span};
pub use language::Language;

/// The longest text that is read at all.
pub const MAX_BYTES: usize = 1 << 20;
/// The spans of `text` read as `language`: none past [`MAX_BYTES`].
pub fn highlight(text: &str, language: Language) -> Vec<Span> {
    if text.len() > MAX_BYTES {
        return Vec::new();
    }
    engine::spans(text, tables::of(language))
}

#[cfg(any(test, kani))]
mod bounded;
#[cfg(test)]
mod tests;
