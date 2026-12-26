//! A binding's `shell_marker` (#745): the environment variable an agent
//! host sets in the shells it spawns, read by `guard check` to tell an
//! agent's shell from a person's terminal.
use super::{Binding, DIR, check};
use crate::defs::{Check, Field, Problem};
use std::io::ErrorKind;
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
/// built-in binding's and every valid binding file's `shell_marker`. With
/// them, what stands there and does not read: its marker is not known, so
/// the caller takes the shell for an agent's.
pub fn markers(kb: &Path) -> (Vec<String>, Vec<Problem>) {
    let mut out: Vec<String> = Binding::claude_code().shell_marker.into_iter().collect();
    let mut unread = Vec::new();
    let mut names = Vec::new();
    let listed = std::fs::read_dir(kb.join(DIR)).and_then(|entries| {
        for entry in entries {
            names.push(entry?.file_name().to_string_lossy().into_owned());
        }
        Ok(())
    });
    if let Err(why) = listed
        && why.kind() != ErrorKind::NotFound
    {
        unread.push(unreadable(DIR, &why));
    }
    names.sort();
    for name in names {
        let Some(stem) = name.strip_suffix(".toml") else {
            continue;
        };
        let path = format!("{DIR}/{name}");
        let text = match writfold_runtime::fs::read_file_to_string(&kb.join(&path)) {
            Ok(text) => text,
            Err(why) if why.kind() == ErrorKind::NotFound => continue,
            Err(why) => {
                unread.push(unreadable(&path, &why));
                continue;
            }
        };
        if let Ok(b) = check(&text, stem, &path)
            && let Some(m) = b.shell_marker
            && !out.contains(&m)
        {
            out.push(m);
        }
    }
    (out, unread)
}

fn unreadable(path: &str, why: &std::io::Error) -> Problem {
    let said = format!("cannot be read: {why}");
    Problem::whole(path, path, "file.unreadable", said)
}
