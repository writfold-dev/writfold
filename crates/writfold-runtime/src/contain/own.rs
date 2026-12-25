//! Writfold's own folder inside a sandbox (#1350): where a folder that holds
//! it is bound, it is read-only there and its stored sign-in reads as empty.
use std::path::{Path, PathBuf};
use std::process::Command;

/// The operator's folders as they are named: `~/.config/writfold`, and the
/// one under `$XDG_CONFIG_HOME`.
pub fn named(home: Option<&Path>, xdg: Option<&Path>) -> Vec<PathBuf> {
    let bases = [
        home.map(|home| home.join(".config")),
        xdg.map(Path::to_owned),
    ];
    (bases.into_iter().flatten())
        .filter(|base| base.is_absolute())
        .map(|base| base.join("writfold"))
        .collect()
}

/// [`named`] for this process.
pub(super) fn here() -> Vec<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    named(var("HOME").as_deref(), var("XDG_CONFIG_HOME").as_deref())
}

/// Where `folder` lies, links followed; a folder that is not there yet is
/// where its parent is.
fn lies(folder: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(folder).ok().or_else(|| {
        let parent = std::fs::canonicalize(folder.parent()?).ok()?;
        Some(parent.join(folder.file_name()?))
    })
}

/// Bind each folder between a writable one of `holders` and each of
/// `folders` onto itself, the outermost first: a folder a mount stands on
/// cannot be renamed, so none can be put in the place of Writfold's own. A
/// bind here covers what was bound below it, so this comes before what the
/// sandbox keeps read-only there.
pub(super) fn pin(cmd: &mut Command, folders: &[PathBuf], holders: &[PathBuf]) {
    let mut between = std::collections::BTreeSet::new();
    for at in folders.iter().filter_map(|folder| lies(folder)) {
        for holder in holders.iter().filter(|holder| at.starts_with(holder)) {
            let above = at.ancestors().skip(1);
            let inside = above.take_while(|folder| *folder != holder.as_path());
            between.extend(inside.filter(|folder| folder.is_dir()).map(Path::to_owned));
        }
    }
    // A set of paths is in order of their parts: a folder before what is in it.
    for folder in between {
        cmd.arg("--bind").arg(&folder).arg(&folder);
    }
}

/// The stored sign-in in `folder` and the files beside it that hold or held
/// one, which no file tool opens either.
fn secrets(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let secret = |name: &str| name.starts_with("auth.json") || name.starts_with(".auth.json");
    let found = entries.filter_map(Result::ok);
    found
        .filter(|entry| entry.file_name().to_str().is_some_and(secret))
        .filter_map(|entry| std::fs::canonicalize(entry.path()).ok())
        .filter(|file| file.is_file())
        .collect()
}

/// Keep each of `folders` as it is in the sandbox `cmd` builds, after every
/// bind: `shown` are the folders bound, each with whether it is writable. A
/// folder that is not there yet is made first, so that the command cannot
/// make it with a settings file in it.
pub(super) fn keep(cmd: &mut Command, folders: &[PathBuf], shown: &[(PathBuf, bool)]) {
    let holding = |at: &Path| {
        let holders = shown.iter().filter(|(folder, _)| at.starts_with(folder));
        holders.map(|(_, write)| *write).reduce(|a, b| a || b)
    };
    for folder in folders {
        let Some(at) = lies(folder) else {
            continue;
        };
        let Some(write) = holding(&at) else {
            continue;
        };
        if write {
            // Made already, or a link that leads nowhere: then there is
            // nothing to bind, and the judge refused the call.
            drop(std::fs::create_dir(&at));
            if at.is_dir() {
                cmd.arg("--ro-bind").arg(&at).arg(&at);
            }
        }
        for secret in secrets(&at) {
            if holding(&secret).is_some() {
                cmd.arg("--ro-bind").arg("/dev/null").arg(secret);
            }
        }
    }
}

#[cfg(test)]
mod tests;
