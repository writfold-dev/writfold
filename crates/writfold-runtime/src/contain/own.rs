//! Writfold's own folder inside a sandbox (#1350, #1450): whatever folder a
//! contained command is given, this one is an empty read-only folder to it,
//! and no folder above it that the command may write can be renamed.
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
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
pub fn here() -> Vec<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    named(var("HOME").as_deref(), var("XDG_CONFIG_HOME").as_deref())
}

/// How many links one path is followed through, as the kernel does.
const MOST_LINKS: usize = 40;

/// Where each link on the way to `path`, an absolute one, lies: the links of
/// every part of it, and of every part of what they lead to.
pub fn links(path: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut left: Vec<PathBuf> = path.components().map(part).rev().collect();
    let mut at = PathBuf::new();
    while let Some(next) = left.pop() {
        if next == Path::new("..") {
            at.pop();
            continue;
        }
        let here = at.join(&next);
        match std::fs::read_link(&here) {
            Ok(target) if found.len() < MOST_LINKS => {
                found.push(here);
                left.extend(target.components().map(part).rev());
            }
            _ => at = here,
        }
    }
    found
}

fn part(component: Component<'_>) -> PathBuf {
    PathBuf::from(component.as_os_str())
}

/// Where `folder` lies, links followed; a folder that is not there yet is
/// where its parent is.
fn lies(folder: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(folder).ok().or_else(|| {
        let parent = std::fs::canonicalize(folder.parent()?).ok()?;
        Some(parent.join(folder.file_name()?))
    })
}

/// The folders strictly between `holder` and `own`, the outermost first:
/// built downward from the holder, so none is at or above it. Nothing when
/// `own` does not lie below the holder.
fn between(holder: &Path, own: &Path) -> Vec<PathBuf> {
    let Ok(below) = own.strip_prefix(holder) else {
        return Vec::new();
    };
    let above_own = below.components().count().saturating_sub(1);
    let mut at = holder.to_owned();
    (below.components().take(above_own))
        .map(|next| {
            at.push(next);
            at.clone()
        })
        .collect()
}

/// The folders a sandbox that may write `holders` holds in place for
/// `folders`, a folder before what is in it.
pub fn pinned(folders: &[PathBuf], holders: &[PathBuf]) -> Vec<PathBuf> {
    let mut all = BTreeSet::new();
    for own in folders.iter().filter_map(|folder| lies(folder)) {
        for holder in holders {
            all.extend(between(holder, &own));
        }
    }
    all.into_iter().filter(|folder| folder.is_dir()).collect()
}

/// Bind each of [`pinned`] onto itself: a folder a mount stands on cannot be
/// renamed, so none can be put in the place of Writfold's own, also when a
/// later mount covers this one. A bind here covers what was bound below it,
/// so this comes before what the sandbox keeps read-only there.
pub(super) fn pin(cmd: &mut Command, folders: &[PathBuf], holders: &[PathBuf]) {
    for folder in pinned(folders, holders) {
        cmd.arg("--bind").arg(&folder).arg(&folder);
    }
}

/// What a sandbox binds back: `folders`, over the home folder `hidden`. Its
/// command starts in `cwd`.
pub(super) struct Shown<'a> {
    pub folders: &'a [PathBuf],
    pub hidden: Option<&'a Path>,
    pub cwd: &'a Path,
}

impl Shown<'_> {
    /// Whether the sandbox shows anything at or in `at`. What lies in the
    /// hidden home is shown only by a bind that holds it or lies in it.
    fn any_of(&self, at: &Path) -> bool {
        let hidden = self.hidden.and_then(lies);
        let back = |folder: PathBuf| at.starts_with(&folder) || folder.starts_with(at);
        !hidden.is_some_and(|home| at.starts_with(home))
            || self
                .folders
                .iter()
                .filter_map(|folder| lies(folder))
                .any(back)
    }
}

/// Cover each of `folders` with an empty read-only folder in the sandbox
/// `cmd` builds, after every bind: nothing in it is read, nothing that
/// appears there later either, and nothing is made in it. One that is not
/// there yet and lies in a folder of `written` is made first, so that the
/// command cannot make it. One the sandbox does not show at all needs no
/// cover, which would only make it appear in the empty home. A command that
/// starts inside one starts in an empty folder of that name.
pub(super) fn cover(
    cmd: &mut Command,
    folders: &[PathBuf],
    written: &[PathBuf],
    shown: &Shown<'_>,
) {
    let found = folders.iter().filter_map(|folder| lies(folder));
    for at in found.filter(|at| shown.any_of(at)) {
        if written.iter().any(|holder| at.starts_with(holder)) {
            // Made already, or a link that leads nowhere, which the judge
            // refused.
            drop(std::fs::create_dir(&at));
        }
        if at.is_dir() {
            cmd.arg("--tmpfs").arg(&at);
            if let Some(cwd) = lies(shown.cwd).filter(|cwd| *cwd != at && cwd.starts_with(&at)) {
                cmd.arg("--dir").arg(cwd);
            }
            cmd.arg("--remount-ro").arg(&at);
        }
    }
}

#[cfg(test)]
mod tests;
