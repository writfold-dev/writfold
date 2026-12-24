//! What the harness files say of this folder's mode (#1297).
use super::read;
use std::path::{Path, PathBuf};
use writfold_core::native::approval::Mode;
use writfold_core::native::mode::stricter;

/// The files' word on the mode of a session in one folder.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ModeFiles {
    /// `[mode] start` of the operator's own file.
    pub start: Option<Mode>,
    /// The operator's own file keeps open in Shift+Tab.
    pub kept: bool,
    /// The operator's ceiling for this folder.
    pub folder: Option<Mode>,
    /// The project's ceiling: the strictest of its files.
    pub project: Option<Mode>,
}

fn lowest(held: Option<Mode>, more: Option<Mode>) -> Option<Mode> {
    match (held, more) {
        (Some(a), Some(b)) => Some(stricter(a, b)),
        (one, other) => one.or(other),
    }
}

/// Whether `folder` is `named` or lies below it, links followed.
fn below(folder: &Path, named: &str, home: &Path) -> Result<bool, String> {
    let path = match named.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None if named == "~" => home.to_path_buf(),
        None => PathBuf::from(named),
    };
    if !path.is_absolute() {
        return Err(format!("`{named}`: a path is absolute or `~/…`"));
    }
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    Ok(real(folder).starts_with(real(&path)))
}

/// What the operator's file and the project's `files` say for `folder`.
pub fn modes(files: &[PathBuf], home: Option<&Path>, folder: &Path) -> Result<ModeFiles, String> {
    let mut said = ModeFiles::default();
    if let Some(home) = home {
        let mine = home.join(".config/writfold/harness.toml");
        if let Some(declared) = read(&mine)? {
            said.start = declared.mode.start.map(|(mode, _)| mode);
            said.kept = declared.mode.open_in_cycle.is_some_and(|(on, _)| on);
            said.folder = declared.mode.most.map(|(mode, _)| mode);
            for under in &declared.mode.under {
                let problem =
                    |why: String| format!("{}: line {}: {why}", mine.display(), under.line);
                let (Some(path), Some(most)) = (&under.path, under.most) else {
                    return Err(problem("`[[mode.under]]` takes `path` and `most`".into()));
                };
                if below(folder, path, home).map_err(problem)? {
                    said.folder = lowest(said.folder, Some(most));
                }
            }
        }
    }
    for file in files {
        if let Some(declared) = read(file)? {
            said.project = lowest(said.project, declared.mode.most.map(|(mode, _)| mode));
        }
    }
    Ok(said)
}
