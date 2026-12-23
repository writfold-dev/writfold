//! A cargo registry shown to commands (#1062): `registry/index` and
//! `registry/cache` of the operator's cargo home, never the home itself.
//! `~/.cargo` holds `credentials.toml`, `credentials` and `config.toml`, and
//! a private registry's token can sit in any of them.
//!
//! `CARGO_HOME` is then that path, which in the sandbox is an empty folder of
//! its own in the hidden home: cargo takes its lock and unpacks crates into
//! it, and it is gone with the command.
//!
//! A git dependency is shown the same way, by its database under `git/db`,
//! from which cargo makes the checkout in that folder. Only the databases the
//! project's `Cargo.lock` names are asked for: each holds a whole
//! repository. One whose Git files name a URL with a sign-in is never shown.
use crate::roots::Roots;
use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use writfold_runtime::contain::gitdir::names_a_sign_in;

const VARIABLE: &str = "CARGO_HOME";

/// The files of a git database that hold the URL it was fetched from.
const HOLD_A_URL: [&str; 3] = ["FETCH_HEAD", "config", "packed-refs"];
/// When each of them last changed, and its length.
type Times = [Option<(i64, i64, u64)>; 3];

/// The cargo home `folder` is one of the git databases of.
fn home_of_db(folder: &Path) -> Option<PathBuf> {
    let db = folder.parent().filter(|db| db.ends_with("git/db"))?;
    Some(db.parent()?.parent()?.to_owned())
}

/// Whether `database` has a sign-in in a URL of its Git files, or one of
/// them cannot be read to tell. Kept by the files' times of change: this is
/// asked before every command.
fn database_tells(database: &Path) -> bool {
    static KEPT: Mutex<BTreeMap<PathBuf, (Times, bool)>> = Mutex::new(BTreeMap::new());
    let times = HOLD_A_URL.map(|file| {
        let meta = std::fs::metadata(database.join(file)).ok()?;
        Some((meta.mtime(), meta.mtime_nsec(), meta.len()))
    });
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, tells)) = kept.get(database).filter(|(at, _)| *at == times) {
        return *tells;
    }
    let tells = HOLD_A_URL
        .iter()
        .any(|file| read(&database.join(file)).map_or(true, |text| names_a_sign_in(&text)));
    kept.insert(database.to_owned(), (times, tells));
    tells
}

/// The text of a database's file; empty when there is none.
fn read(file: &Path) -> std::io::Result<String> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(why) => Err(why),
    }
}

/// Whether showing `folder` would show a git database that tells a sign-in:
/// it is one, or holds them.
pub(super) fn tells_a_sign_in(folder: &Path) -> bool {
    if home_of_db(folder).is_some() {
        return database_tells(folder);
    }
    let held = match () {
        () if folder.ends_with("git/db") => folder.to_owned(),
        () if folder.ends_with("git") => folder.join("db"),
        () => return false,
    };
    let entries = std::fs::read_dir(held).into_iter().flatten().flatten();
    entries
        .map(|entry| entry.path())
        .any(|db| database_tells(&db))
}

/// The name cargo gives the database of a URL, without the hash.
fn named(url: &str) -> Option<&str> {
    url.trim_end_matches('/').rsplit('/').next()
}

/// A repository's URL as two are compared: without a user, a query, a
/// trailing slash or `.git`, and with the host in small letters.
fn same(url: &str) -> Option<String> {
    let url = url.split(['?', '#']).next()?;
    let (scheme, rest) = url.split_once("://")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let path = path.trim_end_matches('/');
    let path = path
        .strip_suffix(".git")
        .unwrap_or(path)
        .trim_end_matches('/');
    Some(format!("{scheme}://{}/{path}", host.to_lowercase()))
}

/// The URLs `database` says it was fetched from.
fn urls(database: &Path) -> Vec<String> {
    let texts = ["FETCH_HEAD", "config"].map(|file| read(&database.join(file)));
    (texts.iter().flatten())
        .flat_map(|text| text.split(|c: char| c.is_whitespace() || c == '"' || c == '\''))
        .filter_map(same)
        .collect()
}

/// The git databases under `cargo` for the sources the lock file of `tree`
/// names: those fetched from such a URL, and those of such a name whose URL
/// cannot be told. A database of the name fetched from elsewhere is another
/// repository and is neither.
pub(super) fn databases(cargo: &Path, tree: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let lock = std::fs::read_to_string(tree.join("Cargo.lock")).unwrap_or_default();
    let wanted: Vec<String> = (lock.lines())
        .filter_map(|line| line.strip_prefix("source = \"git+")?.strip_suffix('"'))
        .filter_map(same)
        .collect();
    let names: Vec<&str> = wanted.iter().filter_map(|url| named(url)).collect();
    let (mut theirs, mut untold) = (Vec::new(), Vec::new());
    let entries = std::fs::read_dir(cargo.join("git/db"))
        .into_iter()
        .flatten();
    for path in entries.flatten().map(|entry| entry.path()) {
        let name = path.file_name().and_then(|name| name.to_str());
        let of = name.and_then(|name| name.rsplit_once('-'));
        if !path.is_dir() || !of.is_some_and(|(of, _)| names.contains(&of)) {
            continue;
        }
        let from = urls(&path);
        // One that tells a sign-in goes on to be left out, and said so.
        if from.iter().any(|url| wanted.contains(url)) || (from.is_empty() && database_tells(&path))
        {
            theirs.push(path);
        } else if from.is_empty() {
            untold.push(path);
        }
    }
    theirs.sort();
    untold.sort();
    (theirs, untold)
}

/// The cargo home `folder` is the registry's index or cache of, or a git
/// database of.
fn home_of(folder: &Path) -> Option<PathBuf> {
    if let Some(home) = home_of_db(folder) {
        return Some(home);
    }
    let registry = folder.parent()?;
    let part = folder.ends_with("index") || folder.ends_with("cache");
    let home = registry
        .parent()
        .filter(|_| registry.ends_with("registry"))?;
    part.then(|| home.to_owned())
}

/// Whether `folder` is one of these, which hold no program.
pub fn is_registry(folder: &Path) -> bool {
    home_of(folder).is_some()
}

/// Point cargo at what is shown. Not when the operator passes their own
/// `CARGO_HOME`, and not when a root shows the cargo home or what holds it:
/// cargo could not write there.
pub(super) fn point(roots: &mut Roots, folder: &Path) {
    // Rustup is pointed the same way, by its settings file.
    let rustup = (folder.ends_with("settings.toml"))
        .then(|| folder.parent())
        .flatten()
        .filter(|rustup| rustup.join("toolchains").is_dir());
    let (variable, home) = match (home_of(folder), rustup) {
        (Some(cargo), _) => (VARIABLE, cargo),
        (None, Some(rustup)) => ("RUSTUP_HOME", rustup.to_owned()),
        (None, None) => return,
    };
    let passed = roots.env.iter().any(|(name, _)| name == variable);
    if passed || roots.bind.iter().any(|root| home.starts_with(root)) {
        return;
    }
    if let Some(home) = home.to_str() {
        roots.env.push((variable.to_owned(), home.to_owned()));
    }
}

/// What cargo says when it needs something of a cargo home that is not here.
const WANTED: [&str; 3] = [
    "no matching package",
    "failed to load source for dependency",
    "you are in the offline mode",
];

/// The line for a result of cargo that failed for want of it.
pub fn only_the_registry(roots: &Roots, output: &str) -> Option<&'static str> {
    let shown = roots.bind.iter().any(|folder| is_registry(folder));
    let wanted = WANTED.iter().any(|words| output.contains(words));
    (shown && wanted).then_some(
        "note: of your cargo home, commands see the registry's index and cache and the git dependencies you showed: not one whose Git files name a URL with a sign-in, and not a [source] replacement or a registry from your own cargo config\n",
    )
}
