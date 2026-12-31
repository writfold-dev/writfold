//! The one question at the first start in a project (#1062): the programs the
//! project's own files call for, and every exact folder they need.
//!
//! The programs are looked for on the operator's `PATH` and looked at, never
//! run. Each folder is offered and bound by the same kernels as every tool
//! root (`fit`, `offers`, `hear`, `binds`), one by one, and a no is kept as
//! well as a yes, so a later start asks only about a folder never answered.
use super::{
    Heard, Roots, Shared, beside_links, bind, browsers, fits, hear, keep, left, loads, offers,
    shown,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// What the first start asks about.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct First {
    /// The programs found under home, and where.
    pub programs: Vec<(String, PathBuf)>,
    /// What a yes shows, read-only, each once.
    pub folders: Vec<PathBuf>,
    /// What may not be shown.
    pub left_out: Vec<PathBuf>,
    /// The libraries that may not be named, and why.
    pub refused: Vec<(PathBuf, &'static str)>,
    /// How many folders are shown already.
    pub already: usize,
}

/// Where this machine keeps things.
#[derive(Clone, Debug, Default)]
pub struct Machine {
    /// The operator's `PATH`.
    pub path: Vec<PathBuf>,
    /// Where cargo and rustup keep their own, when not under home.
    pub cargo_home: Option<PathBuf>,
    pub rustup_home: Option<PathBuf>,
    /// Where Playwright and Puppeteer keep their browsers, when said.
    pub playwright: Option<PathBuf>,
    pub puppeteer: Option<PathBuf>,
}

impl Machine {
    pub fn here() -> Machine {
        let dir = |name| std::env::var_os(name).map(PathBuf::from);
        let path = std::env::var_os("PATH").unwrap_or_default();
        Machine {
            path: std::env::split_paths(&path).collect(),
            cargo_home: dir("CARGO_HOME"),
            rustup_home: dir("RUSTUP_HOME"),
            playwright: dir("PLAYWRIGHT_BROWSERS_PATH"),
            puppeteer: dir("PUPPETEER_CACHE_DIR"),
        }
    }
}

fn has(tree: &Path, files: &[&str]) -> bool {
    files.iter().any(|file| tree.join(file).exists())
}

fn rust(tree: &Path) -> bool {
    has(
        tree,
        &["Cargo.toml", "rust-toolchain.toml", "rust-toolchain"],
    )
}

/// The names the project's files call for.
pub fn wanted(tree: &Path) -> Vec<&'static str> {
    let mut all = Vec::new();
    if rust(tree) {
        all.extend(["cargo", "rustc", "rustfmt", "cargo-clippy"]);
        all.extend(["clippy-driver", "rustup"]);
    }
    if has(tree, &["package.json"]) {
        all.push("node");
        all.push(match () {
            () if has(tree, &["pnpm-lock.yaml"]) => "pnpm",
            () if has(tree, &["yarn.lock"]) => "yarn",
            () => "npm",
        });
    }
    if has(tree, &["pyproject.toml", "requirements.txt", ".venv"]) {
        all.extend(["python3", "uv", "pip"]);
    }
    all.extend(["rg", "gh", "writfold"]);
    all
}

/// The value of `key = "value"` in a small TOML file.
fn quoted(file: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    text.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        let value = value.trim().trim_matches('"');
        (name.trim() == key && !value.is_empty()).then(|| value.to_owned())
    })
}

/// The toolchain rustup would use in `tree`: what the tree names, else the
/// default, as far as the files say.
fn toolchain(rustup: &Path, tree: &Path) -> Option<PathBuf> {
    let plain = || {
        let text = std::fs::read_to_string(tree.join("rust-toolchain")).ok()?;
        let first = text.lines().next().map(str::trim)?;
        (!first.is_empty() && !first.starts_with('[')).then(|| first.to_owned())
    };
    let named = quoted(&tree.join("rust-toolchain.toml"), "channel")
        .or_else(plain)
        .or_else(|| quoted(&rustup.join("settings.toml"), "default_toolchain"))?;
    let entries = std::fs::read_dir(rustup.join("toolchains")).ok()?;
    let mut found: Vec<PathBuf> = (entries.flatten().map(|entry| entry.path()))
        .filter(|path| {
            let name = path.file_name().and_then(|name| name.to_str());
            let rest = name.and_then(|name| name.strip_prefix(&named));
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Whether the project's `rustc` or `cargo` is rustup's: rustup itself
/// under that name, or with `rustup` beside it.
fn launcher(machine: &Machine) -> bool {
    let rustup = |file: PathBuf| file.with_file_name("rustup").is_file();
    ["rustc", "cargo"].iter().any(|name| {
        let found = crate::roots::programs::find(name, &machine.path);
        let real = found.as_ref().and_then(|f| std::fs::canonicalize(f).ok());
        found.is_some_and(rustup) || real.is_some_and(rustup)
    })
}

/// What a Rust project needs beside its programs: the registry's index and
/// cache, git dependency databases (`git/db`, #1107), and where rustup is the
/// launcher its settings and the toolchain's folders.
fn of_rust(home: &Path, tree: &Path, machine: &Machine) -> Vec<PathBuf> {
    let under = |set: &Option<PathBuf>, name| set.clone().unwrap_or_else(|| home.join(name));
    let cargo = under(&machine.cargo_home, ".cargo");
    let registry = cargo.join("registry");
    let mut all = vec![
        registry.join("index"),
        registry.join("cache"),
        cargo.join("git/db"),
    ];
    let rustup = under(&machine.rustup_home, ".rustup");
    if let Some(chain) = toolchain(&rustup, tree).filter(|_| launcher(machine)) {
        all.push(rustup.join("settings.toml"));
        all.extend(beside_links(&chain.join("bin/rustc"), home));
    }
    (all.iter())
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .filter(|path| path.starts_with(home))
        .collect()
}

/// Every program of the project that is under home, and what each needs.
fn found(home: &Path, tree: &Path, machine: &Machine) -> First {
    let mut all = First::default();
    let venv = tree.join(".venv/bin/python");
    let named = wanted(tree).into_iter().filter_map(|name| {
        let file = crate::roots::programs::find(name, &machine.path)?;
        Some((name.to_owned(), file))
    });
    let inside = (venv.exists()).then(|| (".venv's python".to_owned(), venv));
    let mut folders = Vec::new();
    for (name, file) in named.chain(inside) {
        all.refused.extend(loads::refused(&file, home));
        let mut needs = beside_links(&file, home);
        needs.retain(|folder| !folder.starts_with(tree));
        if needs.is_empty() {
            continue;
        }
        let from = (file.parent()).and_then(|parent| std::fs::canonicalize(parent).ok());
        all.programs.push((name, from.unwrap_or(file)));
        folders.extend(needs);
    }
    if rust(tree) {
        folders.extend(of_rust(home, tree, machine));
    }
    let set = [&machine.playwright, &machine.puppeteer];
    folders.extend(browsers::wanted(home, tree, set));
    folders.sort();
    folders.dedup();
    all.folders = folders;
    all.refused.sort();
    all.refused.dedup();
    all
}

/// The session's side of a look: what is shown and answered already.
struct Known {
    roots: Roots,
    answered: BTreeSet<PathBuf>,
}

/// Of what is new, what a yes can show and what it cannot. The walks of
/// `fits` run here without the session's lock.
fn unanswered(known: &Known, mut first: First, (home, tree): (&Path, &Path)) -> Option<First> {
    let answered = |f: &PathBuf| known.roots.bind.contains(f) || known.answered.contains(f);
    first.folders.retain(|folder| !answered(folder));
    let may = |folder: &PathBuf| {
        let fit = !left::known(home, tree, folder) && fits(folder, home, tree, &known.roots);
        // With the operator's own file unread nothing was looked at.
        if !fit && known.roots.problem.is_none() {
            left::keep(home, tree, folder);
        }
        offers(true, fit, Heard::Nothing)
    };
    let (folders, left_out): (Vec<PathBuf>, Vec<PathBuf>) =
        first.folders.into_iter().partition(may);
    // One inside a folder that is loaded from is shown with it. A folder
    // left out takes nothing with it.
    let within = |folder: &&PathBuf| {
        folders.iter().any(|other| {
            other != *folder && folder.starts_with(other) && loads::holds_no_program(other)
        })
    };
    first.folders = (folders.iter().filter(|f| !within(f)).cloned()).collect();
    first.left_out = left_out;
    first.already = known.roots.bind.len();
    (!first.folders.is_empty()).then_some(first)
}

impl Shared {
    /// What the first start asks here; none when every folder the project's
    /// programs need was answered, or there is no operator. It reads much
    /// of the disk, so a session does it beside its loop.
    pub fn first(&self, machine: &Machine) -> Option<First> {
        let (at, present, known) = self.with(|state| {
            let known = Known {
                roots: state.roots.clone(),
                answered: state.heard.keys().cloned().collect(),
            };
            (state.at.clone(), state.present, known)
        });
        let (home, tree) = at.filter(|_| present)?;
        let home = std::fs::canonicalize(&home).unwrap_or(home);
        unanswered(&known, found(&home, &tree, machine), (&home, &tree))
    }

    /// What of `first` is still to ask: a look runs beside the session, and
    /// a folder may have been answered for a command since.
    pub fn still(&self, mut first: First) -> Option<First> {
        self.with(|state| {
            let answered =
                |f: &PathBuf| state.roots.bind.contains(f) || state.heard.contains_key(f);
            first.folders.retain(|folder| !answered(folder));
            first.programs.retain(|(_, folder)| !answered(folder));
            first.already = state.roots.bind.len();
        });
        (!first.folders.is_empty()).then_some(first)
    }

    /// Carry out the answer to the box, and say what was done. Each folder
    /// is looked at again: one that may no longer be shown is neither bound
    /// nor kept as a yes.
    pub fn answer_first(&self, asked: &First, yes: bool) -> String {
        let at = self.with(|state| Some((state.at.clone()?, state.roots.clone())));
        let Some(((home, tree), roots)) = at else {
            return String::new();
        };
        let (bound, refused): (Vec<PathBuf>, Vec<PathBuf>) = (asked.folders.iter().cloned())
            .partition(|folder| !yes || fits(folder, &home, &tree, &roots));
        self.with(|state| {
            for folder in &asked.folders {
                let heard = hear(Heard::Nothing, true, yes && bound.contains(folder));
                state.heard.insert(folder.clone(), heard);
            }
            for folder in bound.iter().filter(|_| yes) {
                bind(&mut state.roots, folder.clone());
            }
        });
        let done = match yes {
            true => said(&bound, &refused, &home),
            false => "Nothing was added, and this will not be asked again here. To be asked: delete the lines in ~/.config/writfold/refused-tool-roots.".to_owned(),
        };
        match keep(&home, &tree, &bound, yes) {
            Ok(()) => done,
            Err(why) => format!("{done}; it could not be kept: {why}"),
        }
    }
}

/// What a yes did.
fn said(bound: &[PathBuf], refused: &[PathBuf], home: &Path) -> String {
    let what = match bound.iter().any(|path| path.is_file()) {
        true => "folders and files",
        false => "folders",
    };
    let shown_now = match bound.len() {
        0 => "nothing was added".to_owned(),
        1 => "1 folder shown read-only in this project until you remove it".to_owned(),
        n => format!("{n} {what} shown read-only in this project until you remove them"),
    };
    if refused.is_empty() {
        return shown_now;
    }
    let names: Vec<String> = refused.iter().map(|f| shown(f, home)).collect();
    let names = names.join(", ");
    format!("{shown_now}; not shown, since it may no longer be: {names}")
}
