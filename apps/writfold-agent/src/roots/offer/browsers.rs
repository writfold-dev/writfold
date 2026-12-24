//! The browsers a project drives (#1317): Playwright and Puppeteer keep
//! theirs in a cache under home, which the sandbox hides, and look for it
//! under `HOME`, which in the sandbox is `/tmp`. The cache is offered like
//! any tool root, and a command is told where it is.
use crate::roots::Roots;
use std::path::{Path, PathBuf};

/// One tool: the packages that name it, its variable and its cache.
struct Kind {
    packages: &'static [&'static str],
    variable: &'static str,
    cache: &'static str,
}

const PLAYWRIGHT: Kind = Kind {
    packages: &["playwright", "playwright-core", "@playwright/test"],
    variable: "PLAYWRIGHT_BROWSERS_PATH",
    cache: ".cache/ms-playwright",
};
const PUPPETEER: Kind = Kind {
    packages: &["puppeteer", "puppeteer-core"],
    variable: "PUPPETEER_CACHE_DIR",
    cache: ".cache/puppeteer",
};

/// Whether the project's own files name one of the tool's packages: a key
/// of `package.json`, or for Playwright a Python requirement.
fn named(tree: &Path, kind: &Kind) -> bool {
    let read = |file: &str| std::fs::read_to_string(tree.join(file)).unwrap_or_default();
    let node = read("package.json");
    let quoted = |package: &&str| node.contains(&format!("\"{package}\""));
    let python = kind.variable == PLAYWRIGHT.variable
        && ["pyproject.toml", "requirements.txt"].iter().any(|file| {
            let word = |c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_');
            read(file).split(word).any(|w| w == "playwright")
        });
    kind.packages.iter().any(quoted) || python
}

/// The caches the project's tools need that are under `home`: where the
/// operator's variable says, else the tool's usual place.
pub(super) fn wanted(home: &Path, tree: &Path, set: [&Option<PathBuf>; 2]) -> Vec<PathBuf> {
    ([PLAYWRIGHT, PUPPETEER].iter().zip(set))
        .filter(|(kind, _)| named(tree, kind))
        .map(|(kind, set)| {
            let set = set.clone().filter(|path| path.is_absolute());
            set.unwrap_or_else(|| home.join(kind.cache))
        })
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .filter(|path| path.starts_with(home) && path.is_dir())
        .collect()
}

/// The tool whose cache `folder` is.
fn of(folder: &Path) -> Option<Kind> {
    [PLAYWRIGHT, PUPPETEER].into_iter().find(|kind| {
        let set = std::env::var_os(kind.variable);
        folder.ends_with(kind.cache) || set.is_some_and(|set| Path::new(&set) == folder)
    })
}

/// Whether `folder` is a browser cache: nothing on `PATH` is in it.
pub fn is_browsers(folder: &Path) -> bool {
    of(folder).is_some()
}

/// Tell commands where the cache that is shown lies. Not when the operator
/// passes the variable themselves.
pub fn point(roots: &mut Roots, folder: &Path) {
    let Some(kind) = of(folder) else { return };
    let passed = roots.env.iter().any(|(name, _)| name == kind.variable);
    if let Some(folder) = folder.to_str().filter(|_| !passed) {
        roots
            .env
            .push((kind.variable.to_owned(), folder.to_owned()));
    }
}
