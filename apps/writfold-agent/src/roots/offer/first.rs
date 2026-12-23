//! The one question at the first start in a project (#1062): the programs the
//! project's own files call for, and every exact folder they need.
//!
//! The programs are looked for on the operator's `PATH` and looked at, never
//! run. Each folder is offered and bound by the same kernels as every tool
//! root (`fit`, `offers`, `hear`, `binds`), one by one, and a no is kept as
//! well as a yes, so a later start asks only about a folder never answered.
use super::{Heard, Shared, State, beside_links, bind, fits, hear, keep, loads, offers};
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
}

impl Machine {
    pub fn here() -> Machine {
        let dir = |name| std::env::var_os(name).map(PathBuf::from);
        let path = std::env::var_os("PATH").unwrap_or_default();
        Machine {
            path: std::env::split_paths(&path).collect(),
            cargo_home: dir("CARGO_HOME"),
            rustup_home: dir("RUSTUP_HOME"),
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
fn wanted(tree: &Path) -> Vec<&'static str> {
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

/// What a Rust project needs beside its programs: the registry's index and
/// cache, and with rustup its settings and the toolchain's folders.
fn of_rust(home: &Path, tree: &Path, machine: &Machine) -> Vec<PathBuf> {
    let under = |set: &Option<PathBuf>, name| set.clone().unwrap_or_else(|| home.join(name));
    let registry = under(&machine.cargo_home, ".cargo").join("registry");
    let mut all = vec![registry.join("index"), registry.join("cache")];
    let rustup = under(&machine.rustup_home, ".rustup");
    if let Some(chain) = toolchain(&rustup, tree) {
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
        let file = crate::tools::run::sandbox::find(name, &machine.path)?;
        Some((name.to_owned(), file))
    });
    let inside = (venv.exists()).then(|| (".venv's python".to_owned(), venv));
    let mut folders = Vec::new();
    for (name, file) in named.chain(inside) {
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
    folders.sort();
    folders.dedup();
    // One inside a folder that is loaded from is shown with it.
    let whole = folders.clone();
    let within = |folder: &PathBuf| {
        let holds = |other: &&PathBuf| {
            *other != folder && folder.starts_with(other) && loads::holds_no_program(other)
        };
        whole.iter().any(|other| holds(&other))
    };
    folders.retain(|folder| !within(folder));
    all.folders = folders;
    all
}

/// Of what is new, what a yes can show and what it cannot.
fn unanswered(state: &State, mut first: First, (home, tree): (&Path, &Path)) -> Option<First> {
    let answered = |f: &PathBuf| state.roots.bind.contains(f) || state.heard.contains_key(f);
    first.folders.retain(|folder| !answered(folder));
    let may = |folder: &PathBuf| {
        let fit = fits(folder, home, tree, &state.roots);
        offers(state.present, fit, Heard::Nothing)
    };
    let (folders, left_out) = first.folders.into_iter().partition(may);
    (first.folders, first.left_out) = (folders, left_out);
    first.already = state.roots.bind.len();
    (state.present && !first.folders.is_empty()).then_some(first)
}

impl Shared {
    /// What the first start asks here; none when every folder the project's
    /// programs need was answered, or there is no operator.
    pub fn first(&self, machine: &Machine) -> Option<First> {
        let (home, tree) = self.with(|state| state.at.clone())?;
        let home = std::fs::canonicalize(&home).unwrap_or(home);
        let found = found(&home, &tree, machine);
        self.with(|state| unanswered(state, found, (&home, &tree)))
    }

    /// Carry out the answer to the box, and say what was done.
    pub fn answer_first(&self, asked: &First, yes: bool) -> String {
        self.with(|state| {
            let Some((home, tree)) = state.at.clone() else {
                return String::new();
            };
            for folder in &asked.folders {
                let heard = hear(Heard::Nothing, true, yes);
                state.heard.insert(folder.clone(), heard);
                if yes && fits(folder, &home, &tree, &state.roots) {
                    bind(&mut state.roots, folder.clone());
                }
            }
            let done = match yes {
                true => format!(
                    "{} folders shown read-only in this project until you remove them",
                    asked.folders.len()
                ),
                false => {
                    "Nothing was added, and this will not be asked again here. To be asked: delete the lines in ~/.config/writfold/refused-tool-roots.".to_owned()
                }
            };
            match keep(&home, &tree, &asked.folders, yes) {
                Ok(()) => done,
                Err(why) => format!("{done}; it could not be kept: {why}"),
            }
        })
    }
}
