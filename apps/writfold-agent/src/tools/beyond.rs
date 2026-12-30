//! The file tools beyond the trees (#1350). The engine judges a path as the
//! host resolved it, links followed; the tool opens exactly that path or
//! nothing, so a link swapped in after the judgement leads nowhere else.
use super::effects::places::{followed, parts};
use super::effects::searched;
use crate::roots::own::never;
use rustix::fs::{Mode, OFlags};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use writfold_harness::claim::Claimed;
use writfold_harness::event::Shown;
use writfold_harness::id::AgentId;
use writfold_harness::tool::{Allowed, Call};
use writfold_harness::wants::{Act, At, Places};

/// `path` as the classifier reads it, from the folder `base`: `~/` is the
/// home folder, and every link is followed as far as the path exists.
pub(crate) fn resolved(base: &Path, path: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let written = match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => base.join(path),
    };
    followed(&written)
}

/// What the box of a file tool beyond the trees names (#1350): the folder
/// of the path, to read or to write, as a command's folders are named.
/// Nothing for a path in a tree, or one that no tool writes.
pub(crate) fn shown(
    (tool, subject, args): (&str, &str, &str),
    (agent, base): (AgentId, &Path),
    (places, session): (&dyn Places, crate::work::Session<'_>),
) -> Vec<Shown> {
    let path = match tool {
        "search" => searched(args),
        _ if crate::tools::read::address::is_addressed(subject) => return Vec::new(),
        _ => subject.to_owned(),
    };
    let write = tool == "edit";
    let (at, _) = match write {
        true => places.path(agent, &path),
        false => places.reading(agent, &path),
    };
    let folder = matches!(at, At::Beyond | At::Guarded)
        .then(|| resolved(base, &path))
        .flatten()
        .and_then(|real| {
            (real.ancestors())
                .find(|at| at.is_dir())
                .map(Path::to_owned)
        });
    let Some(folder) = folder.as_deref().and_then(Path::to_str) else {
        return Vec::new();
    };
    let key = if write { "write" } else { "read" };
    let asked = serde_json::json!({ key: [folder] }).to_string();
    super::run::folders::shown(&asked, session)
}

/// `real` when it lies outside `tree` and `call` holds `act` on exactly it:
/// the judged path, under a folder the box or the classifier named.
pub(crate) fn held(
    (call, allowed): (&Call, &Allowed),
    act: Act,
    (tree, path): (&Path, &str),
) -> Option<PathBuf> {
    let tree = std::fs::canonicalize(tree).ok()?;
    let real = resolved(&tree, path).filter(|real| !real.starts_with(&tree))?;
    let named = parts(&real);
    let judged = (allowed.held.iter()).any(|want| want.act == act && want.name == named);
    let under = (call.shows.iter()).all(|shown| real.starts_with(&shown.path));
    (judged && under).then_some(real)
}

/// `real`, a resolved path, opened to be read; refused when a part of it is
/// now a link to somewhere else.
pub(crate) fn open(real: &Path) -> Result<File, String> {
    // Never waits, on a pipe swapped in for the file.
    let flags =
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(why) = never(real, home.as_deref()) {
        return Err(why.to_owned());
    }
    // A pipe or a device is not opened at all.
    let special = |meta: std::fs::Metadata| {
        let kind = meta.file_type();
        !kind.is_file() && !kind.is_dir() && !kind.is_symlink()
    };
    if real.symlink_metadata().is_ok_and(special) {
        return Err("not a regular file".to_owned());
    }
    let fd = rustix::fs::open(real, flags, Mode::empty()).map_err(|why| why.to_string())?;
    let file = File::from(fd);
    match std::fs::read_link(through(&file)) {
        Ok(now) if now == real => Ok(file),
        _ => Err("it does not lead where it did when this call was judged".to_owned()),
    }
}

/// The path that names what `open` holds, whatever is renamed meanwhile.
pub(crate) fn through(open: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", open.as_raw_fd()))
}

/// The folder `real`'s new file goes in, made as far as it is missing, each
/// part opened where it is named.
pub(crate) fn folder_of(claimed: &Claimed, real: &Path) -> Result<File, String> {
    claimed.of(Act::Write)?;
    let parent = real.parent().ok_or("no parent directory")?;
    let there = (parent.ancestors()).find(|at| at.symlink_metadata().is_ok());
    let there = there.ok_or("no parent directory")?;
    let mut at = open(there)?;
    let mut named = there.to_owned();
    let rest = parent.strip_prefix(there).map_err(|why| why.to_string())?;
    for part in rest.components() {
        named.push(part);
        match std::fs::create_dir(through(&at).join(part)) {
            Ok(()) => {}
            Err(why) if why.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(why) => return Err(why.to_string()),
        }
        at = open(&named)?;
    }
    Ok(at)
}

#[cfg(test)]
mod tests;
