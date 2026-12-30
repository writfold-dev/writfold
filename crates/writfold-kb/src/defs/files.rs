//! Definition file metadata and pure filesystem / TOML helpers shared by
//! `defs`, `agents` (in `run`), and `lint` (in `surface`).
use super::{Origin, Sink, Slot, Value, toml};
use std::path::{Path, PathBuf};
use writfold_sources::diag::{Report, Span};

/// What a file is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Gate,
    Guard,
    Flow,
    /// An instructions file that repeats the flow text (#721).
    FlowText,
    Template,
    Required,
    Mode,
    Deny,
    Delivery,
    Source,
    Store,
    Repo,
    Queries,
    Record,
    Catalog,
    Harness,
    Site,
    Tool,
    Skill,
    Agent,
    RunPolicy,
    VocabKind,
    VocabRelation,
    VocabLifecycle,
    Links,
}

/// One file read: where it is, how it is shown, its text and its faults.
pub struct File {
    pub kind: Kind,
    pub origin: Origin,
    /// The directory holding it.
    pub dir: PathBuf,
    pub stem: String,
    /// As rows show it: `.writfold/gates/unit.toml`, `<repo>:.writfold/…`.
    pub shown: String,
    pub text: String,
    pub report: Report,
}

/// Whether a file parsed with no blocking errors.
pub fn clean(f: &File) -> bool {
    !writfold_core::diag::blocks(f.report.errors(), 0, false)
}

/// The top of the Git repository holding `cwd` (the nearest directory
/// with a `.git` entry), when it is not the KB root's.
pub fn enclosing(kb: &Path, cwd: &Path) -> Option<PathBuf> {
    let kb = std::fs::canonicalize(kb).ok();
    let top = cwd.ancestors().find(|d| d.join(".git").exists())?;
    (std::fs::canonicalize(top).ok() != kb).then(|| top.to_path_buf())
}

/// The words under `key` (a list, or one string) with where each is written.
pub fn words(text: &str, key: &str) -> Vec<(String, Span)> {
    let doc = toml::read(text, &mut Sink::new("", text));
    match doc.get(key).map(|e| &e.value) {
        Some(Slot::Value(v)) => match &v.value {
            Value::List(items) => items.iter().map(|i| (i.str().to_owned(), i.span)).collect(),
            Value::Str(t) => vec![(t.text.clone(), v.span)],
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

pub fn span_of(found: &[(String, Span)], word: &str) -> Option<Span> {
    found.iter().find(|(w, _)| w == word).map(|(_, s)| *s)
}
