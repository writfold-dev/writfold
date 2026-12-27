//! The languages that are read, and the names they go by.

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
    /// Writfold's vocabulary language.
    Vocab,
}

/// The names a fence or a file's ending may say.
const NAMES: [(Language, &[&str]); 19] = [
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
    (Language::Vocab, &["vocab", "writfold-vocab"]),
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
