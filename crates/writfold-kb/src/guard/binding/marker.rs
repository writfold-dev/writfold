//! A binding's `shell_marker` (#745): the environment variable an agent
//! host sets in the shells it spawns, read by `guard check` to tell an
//! agent's shell from a person's terminal.
use super::{Binding, DIR, check};
use crate::defs::{Check, Field};
use std::path::Path;

/// `shell_marker`: the name of an environment variable, or absent.
pub(super) fn read(c: &mut Check<'_>) -> Option<Option<String>> {
    let name = match c.text("shell_marker") {
        Field::Got(t) => t,
        Field::Absent => return Some(None),
        Field::Bad => return None,
    };
    let word = name.str();
    let ok = word
        .chars()
        .next()
        .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
        && word
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    if !ok {
        let why = format!("{word:?} is not an environment variable name");
        c.error("value.form", Some(name.span), why)
            .help("write it as shell_marker = \"CLAUDECODE\"".into());
        return None;
    }
    Some(Some(word.to_owned()))
}

/// The environment variables that say an agent host's shell is here: the
/// built-in binding's and every valid binding file's `shell_marker`.
pub fn markers(kb: &Path) -> Vec<String> {
    let mut out: Vec<String> = Binding::claude_code().shell_marker.into_iter().collect();
    let Ok(entries) = std::fs::read_dir(kb.join(DIR)) else {
        return out;
    };
    let mut files: Vec<_> = entries.flatten().collect();
    files.sort_by_key(|e| e.file_name());
    for e in files {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".toml") else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(e.path()) else {
            continue;
        };
        if let Ok(b) = check(&text, stem, &format!("{DIR}/{name}"))
            && let Some(m) = b.shell_marker
            && !out.contains(&m)
        {
            out.push(m);
        }
    }
    out
}
