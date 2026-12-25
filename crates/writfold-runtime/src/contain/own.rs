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
        if let Ok(secret) = std::fs::canonicalize(at.join("auth.json"))
            && holding(&secret).is_some()
        {
            cmd.arg("--ro-bind").arg("/dev/null").arg(secret);
        }
    }
}

#[cfg(test)]
mod tests;
