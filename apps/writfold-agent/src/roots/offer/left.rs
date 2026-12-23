//! The folders the first start found it may not show (#1062), kept with the
//! time each was last changed, so that an unchanged one is not walked again
//! at every start. Only a refusal is kept: a folder here is at worst left
//! out until it changes, never shown.
use super::super::state_dir;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

fn file(home: &Path) -> PathBuf {
    state_dir(home).join("left-tool-roots")
}

/// The line of `folder` in `tree` as it is now; none for a folder that
/// cannot be read or a path a line cannot hold.
fn line(tree: &Path, folder: &Path) -> Option<String> {
    let meta = std::fs::metadata(folder).ok()?;
    let (tree, folder) = (tree.to_str()?, folder.to_str()?);
    let plain = |s: &str| !s.contains(char::is_control);
    let (at, part) = (meta.mtime(), meta.mtime_nsec());
    (plain(tree) && plain(folder)).then(|| format!("{tree}\t{at}.{part}\t{folder}"))
}

/// Whether `folder` was left out and has not changed since.
pub(super) fn known(home: &Path, tree: &Path, folder: &Path) -> bool {
    let Some(line) = line(tree, folder) else {
        return false;
    };
    let text = std::fs::read_to_string(file(home)).unwrap_or_default();
    text.lines().any(|kept| kept == line)
}

/// Remember that `folder` was left out. A line that cannot be written only
/// costs the next start the walk again.
pub(super) fn keep(home: &Path, tree: &Path, folder: &Path) {
    let Some(line) = line(tree, folder) else {
        return;
    };
    if known(home, tree, folder) || std::fs::create_dir_all(state_dir(home)).is_err() {
        return;
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file(home));
    if let Ok(mut out) = file
        && writeln!(out, "{line}").is_err()
    {
        // Nothing to say: the next start walks the folder again.
    }
}
