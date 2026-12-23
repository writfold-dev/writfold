//! A cargo registry shown to commands (#1062): `registry/index` and
//! `registry/cache` of the operator's cargo home, never the home itself.
//! `~/.cargo` holds `credentials.toml`, `credentials` and `config.toml`, and
//! a private registry's token can sit in any of them.
//!
//! `CARGO_HOME` is then that path, which in the sandbox is an empty folder of
//! its own in the hidden home: cargo takes its lock and unpacks crates into
//! it, and it is gone with the command.
use crate::roots::Roots;
use std::path::{Path, PathBuf};

const VARIABLE: &str = "CARGO_HOME";

/// The cargo home `folder` is the registry's index or cache of.
fn home_of(folder: &Path) -> Option<PathBuf> {
    let registry = folder.parent()?;
    let part = folder.ends_with("index") || folder.ends_with("cache");
    let home = registry
        .parent()
        .filter(|_| registry.ends_with("registry"))?;
    part.then(|| home.to_owned())
}

/// Whether `folder` is one of the two, which holds no program.
pub(super) fn is_registry(folder: &Path) -> bool {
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
        "note: commands see your cargo registry's index and cache only: not git dependencies, and not a [source] replacement or a registry from your own cargo config\n",
    )
}
