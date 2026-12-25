//! What is Writfold's own and no model reaches by its file tools (#1350):
//! the operator's folder, which no tool writes; the credential in it, and
//! the harness's own process, which no file tool opens. Nothing here holds
//! against a command that runs outside the sandbox.
use std::collections::BTreeSet;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use writfold_runtime::contain::own::links;

/// `path` with its links followed as far as it exists; `None` when a part
/// that is not there is climbed out of, or a link leads nowhere.
pub fn followed(path: &Path) -> Option<PathBuf> {
    let (there, real) =
        (path.ancestors()).find_map(|at| Some((at, std::fs::canonicalize(at).ok()?)))?;
    let rest = path.strip_prefix(there).ok()?;
    let mut parts = rest.components();
    if parts.any(|part| part == Component::ParentDir) {
        return None;
    }
    let first = rest.components().next();
    if first.is_some_and(|first| there.join(first).symlink_metadata().is_ok()) {
        return None;
    }
    // Joining nothing would end a file's path with `/`.
    Some(match rest.as_os_str().is_empty() {
        true => real,
        false => real.join(rest),
    })
}

/// The operator's folders, links followed: `~/.config/writfold`, and the one
/// under `$XDG_CONFIG_HOME`.
fn folders(home: Option<&Path>) -> Vec<PathBuf> {
    names(home)
        .iter()
        .filter_map(|name| followed(name))
        .collect()
}

/// The same as they are named.
fn names(home: Option<&Path>) -> Vec<PathBuf> {
    let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    writfold_runtime::contain::own::named(home, xdg.as_deref())
}

/// Whether `path`, a followed one, is or lies in the operator's folder.
pub fn inside(path: &Path, home: Option<&Path>) -> bool {
    folders(home).iter().any(|own| path.starts_with(own))
}

/// Whether writing `path` would write the operator's folder, or could put
/// another in its place: it lies in it, holds it deeper than its own
/// entries, or holds a link on the way to it. The home folder and what holds
/// it are bound by no sandbox, so they are judged as any folder is.
pub fn written(path: &Path, home: Option<&Path>) -> bool {
    taken(path, home) || (!whole(path, home) && !links_in(path, home).is_empty())
}

/// [`written`] for the tree's companions, the work folders: a link there is
/// said at the session's start ([`linked`]) and refuses nothing.
pub fn taken(path: &Path, home: Option<&Path>) -> bool {
    let deeper = || {
        (folders(home).iter())
            .any(|own| own != path && own.starts_with(path) && own.parent() != Some(path))
    };
    inside(path, home) || (!whole(path, home) && deeper())
}

fn whole(path: &Path, home: Option<&Path>) -> bool {
    writfold_runtime::contain::holds_home(path, home)
}

/// The links on the way to the operator's folder that lie in `folder`.
fn links_in(folder: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let names = names(home);
    let all = names.iter().flat_map(|name| links(name));
    all.filter(|at| at != folder && at.starts_with(folder))
        .collect()
}

/// The one line a session starts with when a link on the way to the
/// operator's folder lies in a folder of `written`, those its commands write.
pub fn linked(written: &[PathBuf], home: Option<&Path>) -> Option<String> {
    let found: BTreeSet<PathBuf> = (written.iter())
        .filter_map(|folder| std::fs::canonicalize(folder).ok())
        .flat_map(|folder| links_in(&folder, home))
        .collect();
    let named: Vec<String> = found.iter().map(|at| at.display().to_string()).collect();
    (!named.is_empty()).then(|| {
        format!(
            "a link to Writfold's own folder lies where commands write, and a command in the sandbox could replace it: {}",
            named.join(" ")
        )
    })
}

/// Whether the folder `path` holds the operator's folder, which a command
/// that is shown it therefore finds empty.
pub fn held_in(path: &Path, home: Option<&Path>) -> bool {
    (folders(home).iter()).any(|own| own != path && own.starts_with(path))
}

/// The device and file numbers of the stored credential, by any of its names.
pub fn credential(home: Option<&Path>) -> Vec<(u64, u64)> {
    let files = folders(home).into_iter().map(|own| own.join("auth.json"));
    files
        .filter_map(|file| std::fs::metadata(file).ok())
        .map(|meta| number(&meta))
        .collect()
}

pub fn number(meta: &Metadata) -> (u64, u64) {
    (meta.dev(), meta.ino())
}

/// Whether `path`, a followed one, is an entry of the harness's own process:
/// its number, or the number of one of its threads.
fn own_process(path: &Path) -> bool {
    let Ok(below) = path.strip_prefix("/proc") else {
        return false;
    };
    let first = below.components().next();
    let Some(id) = first.and_then(|part| part.as_os_str().to_str()) else {
        return false;
    };
    id.parse::<u32>().is_ok_and(|id| {
        id == std::process::id() || Path::new("/proc/self/task").join(id.to_string()).exists()
    })
}

/// Why no file tool opens `real`, a followed path, in any mode.
pub fn never(real: &Path, home: Option<&Path>) -> Option<&'static str> {
    if own_process(real) {
        return Some(
            "it is Writfold's own process, whose environment can hold a key; no file tool opens it",
        );
    }
    let stored = folders(home).iter().any(|own| {
        let name = real.strip_prefix(own).ok().and_then(Path::to_str);
        name.is_some_and(|name| name.starts_with("auth.json") || name.starts_with(".auth.json"))
    });
    let same = std::fs::metadata(real).is_ok_and(|meta| credential(home).contains(&number(&meta)));
    (stored || same).then_some(
        "it holds your sign-in, and no file tool opens it: a token has no place in a model's context",
    )
}
