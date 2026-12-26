//! No Git start of Writfold's looks into a submodule.
use super::{GitCommand, Refused};
use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStringExt as _;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// A Git started as `like` is, with `globals` before its subcommand.
fn helper(like: &GitCommand, globals: &[OsString], args: &[&OsStr]) -> Result<Vec<u8>, Refused> {
    let mut command = Command::new(like.command.get_program());
    if like.cleared {
        command.env_clear();
    }
    for (name, value) in like.command.get_envs() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    if let Some(dir) = like.command.get_current_dir() {
        command.current_dir(dir);
    }
    let done = command.args(globals).args(args).output()?;
    match done.status.success() {
        true => Ok(done.stdout),
        false => Err(Refused::Repository(
            String::from_utf8_lossy(&done.stderr).trim().to_owned(),
        )),
    }
}

/// What an `add` of the whole tree started from.
#[derive(Debug)]
pub(super) struct Before {
    /// What the command has before its subcommand.
    globals: Vec<OsString>,
    top: PathBuf,
    links: BTreeSet<PathBuf>,
}

/// The paths a NUL-ended listing names.
fn paths(listed: &[u8], of: impl Fn(&[u8]) -> Option<&[u8]>) -> BTreeSet<PathBuf> {
    (listed.split(|byte| *byte == 0))
        .filter_map(of)
        .map(|path| PathBuf::from(OsString::from_vec(path.to_vec())))
        .collect()
}

fn line(mut said: Vec<u8>) -> PathBuf {
    while said.last() == Some(&b'\n') {
        said.pop();
    }
    PathBuf::from(OsString::from_vec(said))
}

/// The gitlinks of the index, from the top of the tree.
fn links(
    like: &GitCommand,
    globals: &[OsString],
    top: &Path,
) -> Result<BTreeSet<PathBuf>, Refused> {
    let ask = [OsStr::new("-C"), top.as_os_str()];
    let ask = [&ask[..], &["ls-files", "-s", "-z"].map(OsStr::new)].concat();
    let listed = helper(like, globals, &ask)?;
    Ok(paths(&listed, |entry| {
        let at = entry.iter().position(|byte| *byte == b'\t')?;
        let path = entry.get(at.saturating_add(1)..)?;
        entry.starts_with(b"160000 ").then_some(path)
    }))
}

/// The repositories inside the tree that the index does not have yet: Git
/// lists each as its folder.
fn nested(
    like: &GitCommand,
    globals: &[OsString],
    top: &Path,
) -> Result<BTreeSet<PathBuf>, Refused> {
    let ask = [OsStr::new("-C"), top.as_os_str()];
    let others = ["ls-files", "-o", "--exclude-standard", "-z"].map(OsStr::new);
    let listed = helper(like, globals, &[&ask[..], &others[..]].concat())?;
    Ok(paths(&listed, |entry| entry.strip_suffix(b"/")))
}

/// What may be recorded of the gitlink at `at`.
enum Found {
    /// Nothing is checked out there: what is recorded stays.
    Empty,
    /// Gone, a file now, or a checkout whose Git directory is one the
    /// repository keeps for its submodules.
    Record,
    /// Files with no Git directory, or one that is somewhere else.
    LeftOut,
}

fn found(at: &Path, common: &Path) -> Found {
    if !std::fs::symlink_metadata(at).is_ok_and(|meta| meta.is_dir()) {
        return Found::Record;
    }
    let dot = at.join(".git");
    if std::fs::symlink_metadata(&dot).is_err() {
        let empty = std::fs::read_dir(at).is_ok_and(|mut held| held.next().is_none());
        return if empty { Found::Empty } else { Found::LeftOut };
    }
    let named = match std::fs::read_to_string(&dot) {
        Ok(text) => match text.trim_end().strip_prefix("gitdir: ") {
            Some(named) => at.join(named),
            None => return Found::LeftOut,
        },
        Err(_) => dot,
    };
    match std::fs::canonicalize(named) {
        Ok(real) if own(&real, common) => Found::Record,
        _ => Found::LeftOut,
    }
}

/// Whether `git_dir` is where the repository at `common` keeps a submodule's:
/// `modules/`, or that of a work tree of it.
fn own(git_dir: &Path, common: &Path) -> bool {
    let Ok(within) = git_dir.strip_prefix(common) else {
        return false;
    };
    let mut parts = within.components().map(Component::as_os_str);
    match parts.next() {
        Some(first) if first == "modules" => true,
        Some(first) if first == "worktrees" => parts.nth(1).is_some_and(|part| part == "modules"),
        _ => false,
    }
}

/// `path` with its `.` and `..` taken out, by its words alone.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => drop(out.pop()),
            part => out.push(part),
        }
    }
    out
}

/// Make the `add` in `add` leave every submodule alone. One that was named
/// refuses the call. Of the whole tree, a repository that is new in it is
/// not taken, and what was left out is kept for the caller to say.
pub(super) fn keep_out(add: &mut GitCommand) -> Result<(), Refused> {
    let globals: Vec<OsString> = add.command.get_args().map(OsStr::to_owned).collect();
    let ask = |like: &GitCommand, what: &str| {
        let words = ["rev-parse", "--path-format=absolute", what].map(OsStr::new);
        helper(like, &globals, &words).map(line)
    };
    let top = ask(add, "--show-toplevel")?;
    let links = links(add, &globals, &top)?;
    let mut after = false;
    let mut specs = Vec::new();
    for arg in &add.rest {
        let option = !after && arg.as_encoded_bytes().starts_with(b"-");
        after |= arg == "--";
        if !option && arg != "--" {
            specs.push(arg.clone());
        }
    }
    if !specs.is_empty() {
        if links.is_empty() {
            return Ok(());
        }
        let words = ["rev-parse", "--show-prefix"].map(OsStr::new);
        let prefix = line(helper(add, &globals, &words)?);
        for spec in &specs {
            let spec = Path::new(spec);
            let within =
                (spec.strip_prefix(&top)).map_or_else(|_| prefix.join(spec), Path::to_owned);
            let within = plain(&within);
            if let Some(link) = links.iter().find(|link| link.starts_with(&within)) {
                return Err(Refused::Submodule(link.display().to_string()));
            }
        }
        return Ok(());
    }
    let literal = (add.command.get_envs())
        .any(|(name, value)| name == "GIT_LITERAL_PATHSPECS" && value.is_some());
    if literal {
        return Err(Refused::Call(
            "add of the whole tree by literal paths".into(),
        ));
    }
    let common = std::fs::canonicalize(ask(add, "--git-common-dir")?)?;
    let mut record = Vec::new();
    for link in &links {
        match found(&top.join(link), &common) {
            Found::Empty => {}
            Found::Record => record.push(link.as_os_str()),
            Found::LeftOut => add.left_out.push(link.display().to_string()),
        }
    }
    if !record.is_empty() {
        let words = ["update-index", "--add", "--remove", "--"].map(OsStr::new);
        let at = [OsStr::new("-C"), top.as_os_str()];
        helper(add, &globals, &[&at[..], &words[..], &record[..]].concat())?;
    }
    let new = nested(add, &globals, &top)?;
    add.left_out
        .extend(new.iter().map(|path| path.display().to_string()));
    let excluded: Vec<OsString> = (links.iter().chain(&new))
        .map(|path| {
            let mut spec = OsString::from(":(top,exclude,literal)");
            spec.push(path);
            spec
        })
        .collect();
    if !excluded.is_empty() {
        add.rest.push("--".into());
        add.rest.extend(excluded);
    }
    add.before = Some(Before {
        globals,
        top,
        links,
    });
    Ok(())
}

/// Take back out of the index a repository that the `add` recorded after
/// all, one made while it was about to run.
pub(super) fn take_back(add: &mut GitCommand) -> Result<(), Refused> {
    let Some(before) = add.before.take() else {
        return Ok(());
    };
    let now = links(add, &before.globals, &before.top)?;
    let new: Vec<&PathBuf> = now.difference(&before.links).collect();
    if new.is_empty() {
        return Ok(());
    }
    let at = [OsStr::new("-C"), before.top.as_os_str()];
    let words = ["update-index", "--force-remove", "--"].map(OsStr::new);
    let named: Vec<&OsStr> = new.iter().map(|path| path.as_os_str()).collect();
    let args = [&at[..], &words[..], &named[..]].concat();
    helper(add, &before.globals, &args)?;
    add.left_out
        .extend(new.iter().map(|path| path.display().to_string()));
    Ok(())
}
