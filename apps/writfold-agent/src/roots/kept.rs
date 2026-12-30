//! The operator's private folder and accepted tool roots (#548, #1677):
//! one rule for every file kept there (`$XDG_CONFIG_HOME/writfold` when
//! `XDG_CONFIG_HOME` is set and absolute, else `~/.config/writfold`), and
//! one deduplicated project-file list shared by session load and
//! `--accept-tool-roots`.
use std::path::{Path, PathBuf};
use writfold_runtime::contain::own;

/// The operator's and project's harness filename.
pub const HARNESS_FILE: &str = "harness.toml";
/// The project's relative harness path.
pub const PROJECT_HARNESS: &str = ".writfold/harness.toml";

/// The one operator folder for this process (`HOME` and `XDG_CONFIG_HOME`).
pub(crate) fn operator_dir_here() -> Option<PathBuf> {
    own::operator_dir_here()
}

/// The other candidate operator folder for this process, if any.
pub(crate) fn other_operator_dir_here() -> Option<PathBuf> {
    own::other_operator_dir_here()
}

/// Where the operator's private state lives for `home`. When `home` is this
/// process's `$HOME`, honours `$XDG_CONFIG_HOME` through [`own::operator_dir`].
pub(crate) fn state_dir(home: &Path) -> PathBuf {
    let env_home = std::env::var_os("HOME").map(PathBuf::from);
    let xdg = (env_home.as_deref() == Some(home))
        .then(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .flatten();
    own::operator_dir(Some(home), xdg.as_deref())
        .unwrap_or_else(|| home.join(".config").join("writfold"))
}

/// The operator's own `harness.toml` path for `home`.
pub(crate) fn own_harness_file(home: &Path) -> PathBuf {
    state_dir(home).join(HARNESS_FILE)
}

/// The deduplicated list of project harness files (`work_tree` then `kb`),
/// comparing canonical paths when both exist so a KB that is its own work
/// tree appears once (#1677).
pub(crate) fn project_files(work_tree: &Path, kb: &Path) -> Vec<PathBuf> {
    let first = work_tree.join(PROJECT_HARNESS);
    let second = kb.join(PROJECT_HARNESS);
    let same = first == second
        || (std::fs::canonicalize(work_tree).ok().is_some()
            && std::fs::canonicalize(work_tree).ok() == std::fs::canonicalize(kb).ok());
    if same {
        vec![first]
    } else {
        vec![first, second]
    }
}

/// Whether the operator has accepted a list with this digest.
pub fn accepted(home: &Path, digest: &str) -> bool {
    std::fs::read_to_string(state_dir(home).join("accepted-tool-roots"))
        .is_ok_and(|text| text.lines().any(|line| line.trim() == digest))
}

/// Record the operator's acceptance of a list.
pub fn accept(home: &Path, digest: &str) -> std::io::Result<()> {
    use std::io::Write;
    let dir = state_dir(home);
    std::fs::create_dir_all(&dir)?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("accepted-tool-roots"))?;
    writeln!(file, "{digest}")
}
