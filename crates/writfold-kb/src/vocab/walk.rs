//! The files of one vocabulary directory and the namespaces under it
//! (#298): each `.toml` is a declaration, and each subdirectory whose
//! name is a slug opens a namespace, read the same way. A name that
//! starts with `.` is not read, nor is a subdirectory that is not a
//! slug. Shared by the loader and `kb lint`. Tested IO.
use crate::gate::discover::{Lister, classify};
use std::path::Path;

/// Namespaces nest no deeper than this (a link loop ends here).
const DEEPEST: usize = 8;

/// One file found: its namespace and its file name.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub ns: String,
    pub name: String,
}

/// What a directory held: its files, and each directory (path under
/// the root, and why) that could not be listed in full.
#[derive(Default)]
pub struct Walk {
    pub files: Vec<Entry>,
    pub unlisted: Vec<(String, String)>,
}

/// List `dir` (relative to `top`) and every namespace under it, files
/// in the order of their qualified names.
pub fn walk(top: &Path, dir: &str, lister: Lister) -> Walk {
    let mut out = Walk::default();
    visit(top, dir, "", lister, &mut out);
    out.files
        .sort_by_key(|e| super::names::qualify(&e.ns, &e.name));
    out
}

fn visit(top: &Path, dir: &str, ns: &str, lister: Lister, out: &mut Walk) {
    let shown = match ns.is_empty() {
        true => dir.to_owned(),
        false => format!("{dir}/{ns}"),
    };
    let (_, names, why) = classify(&top.join(&shown), lister);
    if let Some(why) = why {
        out.unlisted.push((shown.clone(), why));
    }
    for name in names.into_iter().filter(|n| !n.starts_with('.')) {
        if name.ends_with(".toml") {
            let ns = ns.to_owned();
            out.files.push(Entry { ns, name });
            continue;
        }
        let depth = ns.split('/').filter(|s| !s.is_empty()).count();
        if depth >= DEEPEST || !super::names::is_namespace(&name) {
            continue;
        }
        let inner = super::names::qualify(ns, &name);
        match std::fs::metadata(top.join(&shown).join(&name)) {
            Ok(meta) if meta.is_dir() => visit(top, dir, &inner, lister, out),
            Err(why) if why.kind() != std::io::ErrorKind::NotFound => {
                // A folder that may be there and cannot be looked at.
                out.unlisted
                    .push((format!("{dir}/{inner}"), why.to_string()));
            }
            _ => {}
        }
    }
}
