//! What a program loads from that its own folder does not hold (#1062), and
//! the box's words for all of it.
use super::{credentials, libs, question, shown};
use std::path::{Path, PathBuf};

/// Whether `name` is one a toolchain loads from: `lib`, `libexec`, or the
/// folder of this machine's C libraries, such as `x86_64-conda-linux-gnu`.
fn loaded_from(name: &str) -> bool {
    let triple = name.ends_with("-linux-gnu")
        && name
            .strip_prefix(std::env::consts::ARCH)
            .is_some_and(|rest| rest.starts_with('-'));
    triple || name == "lib" || name == "libexec"
}

/// Whether `folder` holds what programs load beside a `bin`, not programs.
pub(super) fn holds_no_program(folder: &Path) -> bool {
    if folder.ends_with("lib/node_modules/npm/node_modules") {
        return true;
    }
    folder
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(loaded_from)
        && folder.with_file_name("bin").is_dir()
}

/// The folders `PREFIX` has to offer a program at `PREFIX/bin`: `lib`, and
/// where `bin` holds a C compiler, its `libexec` and C libraries.
fn of_prefix(prefix: &Path) -> Vec<PathBuf> {
    let mut all = vec![prefix.join("lib")];
    if prefix.join("bin/cc").exists() {
        let entries = std::fs::read_dir(prefix).into_iter().flatten().flatten();
        let mut more: Vec<PathBuf> = (entries.map(|entry| entry.path()))
            .filter(|path| holds_no_program(path) && !path.ends_with("lib"))
            .collect();
        more.sort();
        all.extend(more);
    }
    all
}

/// What npm runs from inside its package (#1112). The package holds an
/// `.npmrc` of npm's own, so neither it nor the `lib` around it is named.
const NPM_PARTS: [&str; 5] = ["bin", "lib", "node_modules", "index.js", "package.json"];

/// The folder of npm's package that `file` is in: `PREFIX/lib/node_modules/npm`.
fn npm_of(file: &Path) -> Option<&Path> {
    file.ancestors()
        .find(|folder| folder.ends_with("lib/node_modules/npm"))
}

/// The `PREFIX` of a `bin` under `home`, which is no `PREFIX` itself.
fn prefix_of(bin: &Path, home: &Path) -> Option<PathBuf> {
    let prefix = bin.parent().filter(|_| bin.ends_with("bin"))?;
    (prefix != home && prefix.starts_with(home)).then(|| prefix.to_owned())
}

/// The libraries `file` loads that may not be named, and why: what the box
/// says beside the `lib` it then leaves out.
pub(super) fn refused(file: &Path, home: &Path) -> Vec<(PathBuf, &'static str)> {
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
    let Ok(real) = std::fs::canonicalize(file) else {
        return Vec::new();
    };
    let Some(prefix) = real.parent().and_then(|bin| prefix_of(bin, &home)) else {
        return Vec::new();
    };
    match credentials(&prefix.join("lib")) {
        Ok(found) if found.is_empty() => Vec::new(),
        _ => libs::of(&real, &prefix).refused,
    }
}

/// The folders to name beside those on the links of `file`: what its own
/// `PREFIX` holds for it, and the `lib` beside a `bin` of `chain` that the
/// program itself lies in; for npm, the parts of its package instead. Each
/// is a real folder or file, under home, and no `PREFIX` is home.
pub(super) fn beside(file: &Path, chain: &[PathBuf], home: &Path) -> Vec<PathBuf> {
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
    let Ok(real) = std::fs::canonicalize(file) else {
        return Vec::new();
    };
    let prefix_of = |bin: &Path| prefix_of(bin, &home);
    let mut all: Vec<PathBuf> = real
        .parent()
        .and_then(prefix_of)
        .map_or_else(Vec::new, |prefix| of_prefix(&prefix));
    match npm_of(&real).filter(|npm| npm.starts_with(&home)) {
        Some(npm) => all.extend(NPM_PARTS.map(|part| npm.join(part))),
        None => {
            let around = chain.iter().filter_map(|bin| prefix_of(bin));
            all.extend(
                around
                    .map(|prefix| prefix.join("lib"))
                    .filter(|lib| real.starts_with(lib)),
            );
        }
    }
    // Not through a link: what is named is what is shown.
    let named = |meta: std::fs::Metadata| meta.is_dir() || meta.is_file();
    all.retain(|folder| std::fs::symlink_metadata(folder).is_ok_and(named));
    // A folder of the links is named already.
    all.retain(|folder| !chain.contains(folder));
    let program = real.parent().and_then(prefix_of);
    if let Some(prefix) = program {
        by_name(&mut all, &real, &prefix);
    }
    all.sort();
    all.dedup();
    all
}

/// Where `PREFIX/lib` holds a credential file, the libraries `program`
/// loads from it stand in its place, each by name (#1112). With none found,
/// or one that may not be named, the folder stays, to be said to be left out.
fn by_name(all: &mut Vec<PathBuf>, program: &Path, prefix: &Path) {
    let lib = prefix.join("lib");
    if !all.contains(&lib) || credentials(&lib).is_ok_and(|found| found.is_empty()) {
        return;
    }
    let libraries = libs::of(program, prefix);
    if !libraries.found.is_empty() && libraries.refused.is_empty() {
        all.retain(|folder| *folder != lib);
    }
    all.extend(libraries.found);
}

/// The folders of one box: those on the program's links, those it loads
/// from, and those left out.
#[derive(Clone, Copy)]
pub(super) struct Named<'a> {
    pub chain: &'a [PathBuf],
    pub loads: &'a [PathBuf],
    pub left_out: &'a [PathBuf],
}

/// The box's words. Where the whole paths do not fit a question, long
/// folder names are cut.
pub(super) fn words(name: &str, folders: Named<'_>, home: &Path) -> String {
    let whole = |folder: &Path| shown(folder, home);
    let full = worded(name, folders, &whole);
    if question(&full).flaw().is_none() {
        return full;
    }
    let cut = |folder: &Path| short(&shown(folder, home));
    worded(name, folders, &cut)
}

/// `path` with each folder name past 24 characters cut to its first 12.
fn short(path: &str) -> String {
    let cut = |part: &str| match part.char_indices().nth(24) {
        Some(_) => format!("{}...", part.chars().take(12).collect::<String>()),
        None => part.to_owned(),
    };
    path.split('/').map(cut).collect::<Vec<_>>().join("/")
}

/// `a`, `a and b`, `a, b and c`.
fn listed(all: &[String]) -> String {
    match all {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// The folder's own names, when all of `folders` stand in `parent`.
fn within(folders: &[PathBuf], parent: Option<&Path>) -> Option<String> {
    let names = folders.iter().map(|folder| {
        let name = folder.file_name()?.to_str()?;
        (folder.parent() == parent).then(|| name.to_owned())
    });
    Some(listed(&names.collect::<Option<Vec<_>>>()?))
}

fn worded(name: &str, folders: Named<'_>, shown: &dyn Fn(&Path) -> String) -> String {
    let Named {
        chain,
        loads,
        left_out,
    } = folders;
    let ask = "read-only in this project, until you remove";
    let each = |folders: &[PathBuf]| folders.iter().map(|f| shown(f)).collect::<Vec<_>>();
    let left = match left_out {
        [] => String::new(),
        out => format!(" {} may not be shown.", listed(&each(out))),
    };
    let at = match chain {
        [] => String::new(),
        [one] => format!("{name} is installed at {}", shown(one)),
        [first, rest @ ..] => format!(
            "{name} is installed at {}, a link into {}",
            shown(first),
            each(rest).join(" and ")
        ),
    };
    let (libraries, loads): (Vec<PathBuf>, Vec<PathBuf>) =
        (loads.iter().cloned()).partition(|path| libs::named_library(path) && path.is_file());
    // Too many to name in a question: the folder they lie in, and how many.
    if let Some(lib) = libraries.first().and_then(|file| file.parent()) {
        let count = libraries.len();
        let folders: Vec<PathBuf> = chain.iter().chain(&loads).cloned().collect();
        let beside = match folders.as_slice() {
            [] => String::new(),
            all => format!(" and the folders {}", listed(&each(all))),
        };
        return format!(
            "{name} loads {count} library files from {}{beside}. Show those files, no other there, {ask} them?",
            shown(lib)
        );
    }
    let loads = loads.as_slice();
    if loads.is_empty() {
        return match chain.len() {
            0 => String::new(),
            1 => format!("{at}, which commands cannot see.{left} Show that folder {ask} it?"),
            _ => format!("{at}; commands cannot see either.{left} Show these folders {ask} them?"),
        };
    }
    if !chain.is_empty() {
        // Beside the folder the program is really in, a name is enough.
        let beside = within(loads, chain.last().and_then(|bin| bin.parent()));
        let from = beside.unwrap_or_else(|| listed(&each(loads)));
        return format!("{at}; it loads from {from} beside it. Show these folders {ask} them?");
    }
    let parent = loads.first().and_then(|folder| folder.parent());
    let from = match (loads, parent) {
        ([_, _, ..], Some(parent)) => {
            within(loads, Some(parent)).map(|names| format!("{names} in {}", shown(parent)))
        }
        _ => None,
    };
    let from = from.unwrap_or_else(|| listed(&each(loads)));
    let (that, it) = match loads {
        [_] => ("that folder", "it"),
        _ => ("those folders", "them"),
    };
    format!("{name} loads from {from}, which commands cannot see. Show {that} {ask} {it}?")
}
