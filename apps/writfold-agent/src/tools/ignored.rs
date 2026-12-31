//! What Git ignores in a work tree (#955), asked so that nothing a
//! repository holds picks a program to run or a file to read beyond its
//! ignore files: no fsmonitor, no hooks, no `core.excludesFile`, no lazy
//! fetch, and the work tree is the one named. [`folders`] is what an
//! inventory leaves out; [`rows`] is every ignored path, for `search`.
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use writfold_runtime::git::start::{self, At, Does, Env, Git, GitCommand, Programs};

/// How long Git may take before it is said not to have answered.
pub const PATIENCE: Duration = Duration::from_secs(10);

/// The top of the work tree `tree` is in: the nearest folder at or above it
/// that holds `.git`.
fn top(tree: &Path) -> Option<&Path> {
    (tree.ancestors()).find(|folder| std::fs::symlink_metadata(folder.join(".git")).is_ok())
}

/// Git in `tree`, with `args`, the first of them the subcommand.
fn git(tree: &Path, args: &[&str]) -> Option<GitCommand> {
    let (subcommand, rest) = args.split_first()?;
    let program = start::host_git().ok()?;
    let at = top(tree).map_or(At::Folder(tree), |top| At::Tree { dir: tree, top });
    let does = Does::reading(subcommand, rest, Programs::Off);
    let mut git = start::start(Git::Found(&program), Env::Operator, at, does, subcommand).ok()?;
    git.setting("core.excludesFile", "/dev/null")
        .setting("core.ignoreCase", "false")
        .env("GIT_NO_LAZY_FETCH", "1")
        .args(rest);
    Some(git)
}

/// What `git` prints given `input`, when it exits with a code of `good`
/// before `give_up` says to stop.
fn answer(
    mut git: GitCommand,
    input: Vec<u8>,
    good: &[i32],
    give_up: &dyn Fn() -> bool,
) -> Option<Vec<u8>> {
    let mut child = git
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // Both ends on Tokio blocking tasks: neither pipe may fill while the other waits.
    let to = child.stdin.take()?;
    let mut from = child.stdout.take()?;
    let (wrote_tx, wrote_rx) = tokio::sync::oneshot::channel();
    let (read_tx, read_rx) = tokio::sync::oneshot::channel();
    let scope = crate::runtime::Scope::new();
    scope.spawn_blocking(move || {
        let mut to = to;
        let _ = wrote_tx.send(to.write_all(&input).is_ok());
    });
    scope.spawn_blocking(move || {
        let mut said = Vec::new();
        let _ = read_tx.send(from.read_to_end(&mut said).map(|_| said));
    });
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if !give_up() => std::thread::sleep(Duration::from_millis(1)),
            Ok(None) | Err(_) => {
                child.kill().and_then(|()| child.wait()).ok();
                break None;
            }
        }
    };
    scope.join_all();
    let said = read_rx.blocking_recv().ok().and_then(Result::ok);
    let written = wrote_rx.blocking_recv().ok().unwrap_or(false);
    let good = status?.code().is_some_and(|code| good.contains(&code));
    (written && good).then_some(said?)
}

/// The names between the NULs.
fn names(said: &[u8]) -> impl Iterator<Item = &[u8]> {
    said.split(|byte| *byte == 0).filter(|row| !row.is_empty())
}

/// Every untracked path Git ignores in `tree`, relative to it; a folder that
/// holds nothing else ends in `/`. `None` when Git did not answer.
pub fn rows(tree: &Path, give_up: &dyn Fn() -> bool) -> Option<Vec<Vec<u8>>> {
    let ask = git(
        tree,
        &[
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
        ],
    )?;
    let said = answer(ask, Vec::new(), &[0], give_up)?;
    Some(names(&said).map(<[u8]>::to_vec).collect())
}

/// Whether the folder ignores all it holds by its own `.gitignore`, as a
/// virtual environment and the Python caches do: `*` and nothing else, so
/// what is written there later is ignored too.
fn ignores_itself(folder: &Path) -> bool {
    let file = folder.join(".gitignore");
    // Git does not follow a link here, so neither does this.
    let plain = std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file() && m.len() < 4096);
    plain
        && std::fs::read_to_string(file).is_ok_and(|text| {
            let mut rules = (text.lines().map(str::trim_end))
                .filter(|line| !line.is_empty() && !line.starts_with('#'));
            rules.next() == Some("*") && rules.next().is_none()
        })
}

/// Whether leaving `folder` out would leave out `.git`, `.writfold/` or the
/// KB, which are always looked at.
fn protected(folder: &Path, tree: &Path, kb: &Path) -> bool {
    let guarded = |name: &str| folder.components().any(|part| part.as_os_str() == name);
    let kb = kb.strip_prefix(tree).ok();
    let kb = kb.filter(|kb| !kb.as_os_str().is_empty());
    guarded(".git")
        || guarded(".writfold")
        || kb.is_some_and(|kb| kb.starts_with(folder) || folder.starts_with(kb))
}

/// The folders under `tree` that Git ignores whole: it lists them as holding no
/// tracked file, and the folder itself matches an ignore rule (or ignores all
/// it holds). A folder whose files merely happen to be ignored today is not
/// one. A tree with no repository has none. `None` when Git did not answer:
/// that is never "nothing is ignored".
pub fn folders(tree: &Path, kb: &Path) -> Option<BTreeSet<PathBuf>> {
    if top(tree).is_none() {
        return Some(BTreeSet::new());
    }
    let end = Instant::now() + PATIENCE;
    let give_up = move || Instant::now() >= end;
    let listed: Vec<PathBuf> = (rows(tree, &give_up)?.iter())
        .filter_map(|row| row.strip_suffix(b"/"))
        .map(|row| PathBuf::from(OsStr::from_bytes(row)))
        .filter(|folder| !protected(folder, tree, kb))
        .collect();
    // `./` so that no name is read as a pathspec.
    let mut input = Vec::new();
    for folder in &listed {
        input.extend_from_slice(b"./");
        input.extend_from_slice(folder.as_os_str().as_bytes());
        input.push(0);
    }
    let matched = if listed.is_empty() {
        Vec::new()
    } else {
        let ask = git(tree, &["check-ignore", "-z", "--stdin"])?;
        // It exits 1 when no path matched.
        answer(ask, input, &[0, 1], &give_up)?
    };
    let mut out: BTreeSet<PathBuf> = names(&matched)
        .map(|row| row.strip_prefix(b"./").unwrap_or(row))
        .map(|row| PathBuf::from(OsStr::from_bytes(row)))
        .collect();
    out.extend((listed.into_iter()).filter(|folder| ignores_itself(&tree.join(folder))));
    Some(out)
}

#[cfg(test)]
mod tests;
