//! A cargo cache shown to commands (#1062, #1107): `registry/index`,
//! `registry/cache`, and `git/db` of the operator's cargo home, never the
//! home itself. `~/.cargo` holds `credentials.toml`, `credentials` and
//! `config.toml`, and a private registry's token can sit in any of them.
//!
//! `CARGO_HOME` is then that path, which in the sandbox is an empty folder of
//! its own in the hidden home: cargo takes its lock, unpacks crates into
//! `registry/src`, and checks out git dependencies into `git/checkouts` on
//! tmpfs, all discarded when the command ends.
use crate::roots::Roots;
use std::path::{Path, PathBuf};
use writfold_runtime::contain::gitdir::bare_has_secret;

const VARIABLE: &str = "CARGO_HOME";

/// Whether `folder` is `<cargo-home>/git/db` (#1107).
pub fn is_git_db(folder: &Path) -> bool {
    folder.ends_with("db") && folder.parent().is_some_and(|p| p.ends_with("git"))
}

/// The cargo home `folder` is a shown cache subdirectory of (`registry/index`,
/// `registry/cache`, or `git/db`).
fn home_of(folder: &Path) -> Option<PathBuf> {
    let parent = folder.parent()?;
    let registry =
        parent.ends_with("registry") && (folder.ends_with("index") || folder.ends_with("cache"));
    let git = parent.ends_with("git") && folder.ends_with("db");
    (registry || git)
        .then(|| parent.parent().map(Path::to_owned))
        .flatten()
}

/// Whether `folder` is one of the shown cargo cache directories, which hold no
/// program.
pub fn is_registry(folder: &Path) -> bool {
    home_of(folder).is_some()
}

/// Whether a `<cargo-home>/git/db` directory contains any bare repository whose
/// Git config embeds a credential in a remote URL, includes external files, or
/// cannot be read (#1107). Fails closed on unreadable directories.
pub fn git_db_has_secret(folder: &Path) -> bool {
    if !is_git_db(folder) {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return true;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return true;
        };
        let path = entry.path();
        if path.is_dir() && bare_has_secret(&path) {
            return true;
        }
    }
    false
}

/// Point cargo at what is shown. Not when the operator passes their own
/// `CARGO_HOME`, and not when a root shows the cargo home or what holds it:
/// cargo could not write there.
pub fn point(roots: &mut Roots, folder: &Path) {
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
    if !shown || !wanted {
        return None;
    }
    let has_git_db = roots.bind.iter().any(|folder| is_git_db(folder));
    Some(match has_git_db {
        true => {
            "note: commands see your cargo registry's index/cache and git/db only (never ~/.cargo/config.toml or tokens); pass non-secret [source] or [registries] settings via CARGO_SOURCE_* / CARGO_REGISTRIES_* in [run] env\n"
        }
        false => {
            "note: commands see your cargo registry's index and cache only: not git/db dependencies, and not ~/.cargo/config.toml (pass non-secret [source] or [registries] settings via CARGO_SOURCE_* / CARGO_REGISTRIES_* in [run] env)\n"
        }
    })
}
