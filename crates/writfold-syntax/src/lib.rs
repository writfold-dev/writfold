//! Syntax colouring (#1457): text and a language in, spans out.
//!
//! The spans say where a class of word stands. They never give text, so a
//! layout made without them is the layout made with them. What is promised,
//! for any text at all: spans are sorted, do not overlap, lie inside the
//! text and start and end on character boundaries. Past a bound, on a parse
//! that takes too long, or on a fault behind it, there are no spans.
//!
//! Most languages are read by their tree-sitter grammar, with the grammar's
//! own queries. Lean, SQL and Markdown have a small lexer here instead: the
//! Lean grammar has no release and is 8 MB, SQL's is 13 MB.
mod lexed;
mod parsed;

/// What a run of text is. The rest of the text has no span.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Class {
    Comment,
    /// Keywords and operators, and a tag's name.
    Keyword,
    Function,
    /// A parameter and `self`.
    Variable,
    String,
    /// Numbers and constants.
    Number,
    Type,
}

/// Bytes `start..end` of the text are of `class`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub class: Class,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Language {
    Rust,
    Python,
    JavaScript,
    TypeScript,
    Tsx,
    Go,
    C,
    Cpp,
    Java,
    Shell,
    Json,
    Toml,
    Yaml,
    Html,
    Css,
    Sql,
    Markdown,
    Lean,
}

/// The names a fence or a file's ending may say.
const NAMES: [(Language, &[&str]); 18] = [
    (Language::Rust, &["rs", "rust"]),
    (Language::Python, &["py", "python", "pyi"]),
    (
        Language::JavaScript,
        &["js", "javascript", "mjs", "cjs", "jsx"],
    ),
    (Language::TypeScript, &["ts", "typescript", "mts", "cts"]),
    (Language::Tsx, &["tsx"]),
    (Language::Go, &["go", "golang"]),
    (Language::C, &["c", "h"]),
    (Language::Cpp, &["cpp", "c++", "cc", "cxx", "hpp", "hh"]),
    (Language::Java, &["java"]),
    (Language::Shell, &["sh", "bash", "shell", "zsh"]),
    (Language::Json, &["json", "jsonc"]),
    (Language::Toml, &["toml"]),
    (Language::Yaml, &["yaml", "yml"]),
    (Language::Html, &["html", "htm"]),
    (Language::Css, &["css"]),
    (Language::Sql, &["sql"]),
    (Language::Markdown, &["md", "markdown"]),
    (Language::Lean, &["lean", "lean4"]),
];

impl Language {
    /// The language a fence's info string names: its first word.
    pub fn named(info: &str) -> Option<Language> {
        let word = info.split([' ', ',', '{']).next().unwrap_or_default();
        let word = word.trim_start_matches('.').to_ascii_lowercase();
        (NAMES.iter())
            .find(|(_, names)| names.contains(&word.as_str()))
            .map(|(language, _)| *language)
    }

    /// The language of a file, by its ending or its whole name.
    pub fn of_path(path: &str) -> Option<Language> {
        let name = path.rsplit('/').next().unwrap_or(path);
        match name {
            "Cargo.lock" => return Some(Language::Toml),
            ".bashrc" | ".zshrc" | ".profile" => return Some(Language::Shell),
            _ => {}
        }
        let (_, ending) = name.rsplit_once('.')?;
        Language::named(ending)
    }
}

/// The longest text that is read at all.
pub const MAX_BYTES: usize = 1 << 20;
/// The deepest nesting of brackets a grammar is given: past it, recovering
/// from an error takes a parser seconds that no deadline stops.
const MAX_DEPTH: usize = 512;

fn too_deep(text: &str) -> bool {
    let mut depth = 0_usize;
    text.bytes().any(|byte| {
        match byte {
            b'(' | b'[' | b'{' => depth = depth.saturating_add(1),
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth > MAX_DEPTH
    })
}

/// The spans of `text` read as `language`: none where it is not read.
pub fn highlight(text: &str, language: Language) -> Vec<Span> {
    if text.len() > MAX_BYTES {
        return Vec::new();
    }
    let found = match language {
        Language::Sql | Language::Markdown | Language::Lean => lexed::spans(text, language),
        _ if too_deep(text) => Vec::new(),
        _ => parsed::spans(text, language),
    };
    checked(text, found)
}

/// What the boundary promises, held whatever stands behind it: a span that
/// is out of order, empty, outside the text or inside a character is left out.
fn checked(text: &str, found: Vec<Span>) -> Vec<Span> {
    let mut end = 0;
    let mut kept = found;
    kept.retain(|span| {
        let good = span.start >= end
            && span.start < span.end
            && text.is_char_boundary(span.start)
            && text.is_char_boundary(span.end);
        if good {
            end = span.end;
        }
        good
    });
    kept
}

#[cfg(test)]
mod tests;
