//! No Git start of Writfold's looks into a submodule.
use super::{GitCommand, Refused};
use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStringExt as _;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// A Git started as `like` is, before its subcommand.
fn helper(like: &GitCommand, args: &[&OsStr]) -> Result<Vec<u8>, Refused> {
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
    let done = command.args(like.command.get_args()).args(args).output()?;
    match done.status.success() {
        true => Ok(done.stdout),
        false => Err(Refused::Repository(
            String::from_utf8_lossy(&done.stderr).trim().to_owned(),
        )),
    }
}

fn line(mut said: Vec<u8>) -> PathBuf {
    while said.last() == Some(&b'\n') {
        said.pop();
    }
    PathBuf::from(OsString::from_vec(said))
}

/// The gitlinks of the index, from the top of the tree.
fn links(like: &GitCommand, top: &Path) -> Result<BTreeSet<PathBuf>, Refused> {
    let ask = ["ls-files", "-s", "-z"].map(OsStr::new);
    let listed = helper(
        like,
        &[&[OsStr::new("-C"), top.as_os_str()], &ask[..]].concat(),
    )?;
    Ok((listed.split(|byte| *byte == 0))
        .filter(|entry| entry.starts_with(b"160000 "))
        .filter_map(|entry| {
            let at = entry.iter().position(|byte| *byte == b'\t')?;
            let path = entry.get(at.saturating_add(1)..)?;
            Some(PathBuf::from(OsString::from_vec(path.to_vec())))
        })
        .collect())
}

/// What may be recorded of the gitlink at `at`.
enum Found {
    /// Nothing is checked out there: what is recorded stays.
    Empty,
    /// Gone, a file now, or a checkout whose Git directory is in `common`.
    Record,
    /// Its Git directory is somewhere else.
    LeftOut,
}

fn found(at: &Path, common: &Path) -> Found {
    if !std::fs::symlink_metadata(at).is_ok_and(|meta| meta.is_dir()) {
        return Found::Record;
    }
    let dot = at.join(".git");
    if std::fs::symlink_metadata(&dot).is_err() {
        return Found::Empty;
    }
    let named = match std::fs::read_to_string(&dot) {
        Ok(text) => match text.trim_end().strip_prefix("gitdir: ") {
            Some(named) => at.join(named),
            None => return Found::LeftOut,
        },
        Err(_) => dot,
    };
    match std::fs::canonicalize(named) {
        Ok(real) if real.starts_with(common) => Found::Record,
        _ => Found::LeftOut,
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
/// refuses the call.
pub(super) fn keep_out(add: &mut GitCommand) -> Result<(), Refused> {
    let asked = |what: &str| ["rev-parse", "--path-format=absolute", what].map(OsString::from);
    let ask = |like: &GitCommand, what: &str| {
        let words = asked(what);
        let words: Vec<&OsStr> = words.iter().map(OsString::as_os_str).collect();
        helper(like, &words).map(line)
    };
    let top = ask(add, "--show-toplevel")?;
    let links = links(add, &top)?;
    if links.is_empty() {
        return Ok(());
    }
    let prefix = line(helper(
        add,
        &[OsStr::new("rev-parse"), OsStr::new("--show-prefix")],
    )?);
    let mut after = false;
    let mut specs = Vec::new();
    for arg in &add.rest {
        let option = !after && arg.as_encoded_bytes().starts_with(b"-");
        after |= arg == "--";
        if !option && arg != "--" {
            specs.push(arg.clone());
        }
    }
    for spec in &specs {
        let spec = Path::new(spec);
        let within = spec
            .strip_prefix(&top)
            .map_or_else(|_| prefix.join(spec), Path::to_owned);
        let within = plain(&within);
        if let Some(link) = links.iter().find(|link| link.starts_with(&within)) {
            return Err(Refused::Submodule(link.display().to_string()));
        }
    }
    if !specs.is_empty() {
        return Ok(());
    }
    let literal = (add.command.get_envs())
        .any(|(name, value)| name == "GIT_LITERAL_PATHSPECS" && value.is_some());
    if literal {
        return Err(Refused::Call(
            "add of the whole tree by literal paths".into(),
        ));
    }
    let common = ask(add, "--git-common-dir")?;
    let common = std::fs::canonicalize(common)?;
    let mut record = Vec::new();
    for link in &links {
        match found(&top.join(link), &common) {
            Found::Empty => {}
            Found::Record => record.push(link.as_os_str()),
            Found::LeftOut => add.left_out.push(link.display().to_string()),
        }
    }
    if !record.is_empty() {
        let ask = ["update-index", "--add", "--remove", "--"].map(OsStr::new);
        let at = [OsStr::new("-C"), top.as_os_str()];
        helper(add, &[&at[..], &ask[..], &record[..]].concat())?;
    }
    add.rest.push("--".into());
    for link in &links {
        let mut spec = OsString::from(":(top,exclude,literal)");
        spec.push(link);
        add.rest.push(spec);
    }
    Ok(())
}
