//! One crate's references across modules, and what about its source the
//! check refuses to read past.
use super::{git, refs, renames, resolve::Names, tree};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

/// The node of the items written in `lib.rs` or `main.rs` itself.
pub const ROOT: &str = "crate";

pub struct Site {
    pub path: PathBuf,
    pub line: usize,
    pub written: String,
    /// The module named, when the edge is to what it re-exports.
    pub through: Option<String>,
}

#[derive(Default)]
pub struct Measured {
    /// Top-level modules outside tests, with their lines.
    pub modules: BTreeMap<String, usize>,
    pub edges: BTreeMap<(String, String), Vec<Site>>,
    /// Where a `git` is named to be run ([`super::git`]).
    pub git: Vec<(PathBuf, usize)>,
    /// Where a file is renamed or linked ([`super::renames`]).
    pub renames: Vec<(PathBuf, usize)>,
    /// File, line and why.
    pub refused: Vec<(PathBuf, usize, String)>,
}

pub fn measure(crate_root: &Path) -> Result<Measured, String> {
    let tree = tree::load(crate_root)?;
    let names = Names::new(&tree.sources);
    let mut measured = Measured {
        git: git::starts(&tree.sources),
        renames: renames::found(&tree.sources),
        ..Measured::default()
    };
    for name in names.top_modules() {
        measured.modules.insert(name, 0);
    }
    for source in tree.sources.iter().filter(|source| !source.test) {
        if let Some(lines) = source
            .module
            .first()
            .and_then(|top| measured.modules.get_mut(top))
        {
            *lines += source.lines;
        }
    }
    for path in tree.unreached {
        let why = "no `mod` declaration reaches this file, so its references are not read";
        measured.refused.push((path, 1, why.to_owned()));
    }
    for written in refs::written(&tree.sources) {
        let Some(source) = tree.sources.get(written.source) else {
            continue;
        };
        let here = written.module.first().map_or(ROOT, String::as_str);
        let first = written.segments.first().map_or("", String::as_str);
        let anchored = matches!(first, "crate" | "$crate" | "super" | "self");
        // A bare name outside the root was counted where it was imported.
        if !anchored && !written.module.is_empty() {
            continue;
        }
        let Some(path) = names.absolute(&written.segments, &written.module) else {
            continue;
        };
        let text = written.segments.join("::");
        if written.import && path.is_empty() && (written.glob || written.rename.is_some()) {
            let why = format!(
                "`use {text}{}` names the crate root anew, which hides which modules are \
                 used; import what you need by name",
                if written.glob { "::*" } else { " as .." }
            );
            measured
                .refused
                .push((source.path.clone(), written.line, why));
            continue;
        }
        let Some(landing) = names.land(&path) else {
            continue;
        };
        let direct = landing.direct.unwrap_or_else(|| ROOT.to_owned());
        if direct == here {
            continue;
        }
        let defined = landing.defined.filter(|d| *d != direct && d != here);
        let mut add = |to: String, through: Option<String>| {
            let site = Site {
                path: source.path.clone(),
                line: written.line,
                written: text.clone(),
                through,
            };
            let edge = (here.to_owned(), to);
            measured.edges.entry(edge).or_default().push(site);
        };
        if let Some(defined) = defined {
            add(defined, Some(direct.clone()));
        }
        add(direct, None);
    }
    Ok(measured)
}

/// The modules named in `edges`, once each.
pub fn modules_of<'a>(edges: impl Iterator<Item = &'a (String, String)>) -> BTreeSet<&'a str> {
    edges.flat_map(|(a, b)| [a.as_str(), b.as_str()]).collect()
}
