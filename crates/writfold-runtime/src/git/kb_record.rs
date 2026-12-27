//! The Git commands of a write that commits what it wrote (#1724), each one
//! start: who the operator is, what Git says of the written paths, the blobs,
//! the commit, the shared index and the branch. No hook runs, nothing is
//! signed, and no command here walks the work tree.
use super::kb::{KbRepository, object_id};
use super::kb_spawn::{read, read_as_operator, read_set, write_set};
use super::{GitBudgets, GitError, GitExecutable};
use std::sync::atomic::AtomicBool;
use writfold_domain::GitObjectId;

/// What every command here is run with.
#[derive(Clone, Copy)]
pub struct KbAs<'a> {
    pub executable: &'a GitExecutable<'a>,
    pub repository: KbRepository<'a>,
    pub budgets: GitBudgets,
    pub cancelled: &'a AtomicBool,
}

/// One path as `git status` has it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KbEntry {
    pub path: String,
    /// Not in the index and not ignored.
    pub untracked: bool,
    /// The index against HEAD, and the work tree against the index (`.` for
    /// no difference); `U` for a path that is not merged.
    pub staged: char,
    pub open: char,
    /// HEAD's and the index's blob; `None` where the side has none.
    pub head: Option<GitObjectId>,
    pub index: Option<GitObjectId>,
    /// The modes of HEAD's entry and of the work tree's file.
    pub head_mode: u32,
    pub work_mode: u32,
}

/// The tip, the branch and the entries of the paths asked about. A path that
/// Git has nothing to say of is clean, ignored or absent.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct KbLook {
    /// `None` before the first commit.
    pub head: Option<GitObjectId>,
    /// `None` on a detached HEAD.
    pub branch: Option<String>,
    pub entries: Vec<KbEntry>,
}

fn text(bytes: Vec<u8>, what: &'static str) -> Result<String, GitError> {
    String::from_utf8(bytes).map_err(|_not_utf8| GitError::Malformed(what))
}

/// `git var -l` as the operator: their identity and the configuration that
/// holds for them in this repository.
pub fn kb_vars(with: KbAs<'_>) -> Result<String, GitError> {
    let args = ["var", "-l"];
    let out = read_as_operator(
        with.executable,
        with.repository,
        &args,
        with.budgets,
        with.cancelled,
    )?;
    text(out, "var answer")
}

/// `status` of `paths` alone. `excludes` is the operator's own ignore file,
/// which the closed environment would not read.
pub fn kb_look(
    with: KbAs<'_>,
    paths: &[String],
    excludes: Option<&str>,
) -> Result<KbLook, GitError> {
    let mut args = vec![
        "status",
        "--porcelain=v2",
        "--branch",
        "-z",
        "--untracked-files=all",
        "--no-renames",
        "--",
    ];
    args.extend(paths.iter().map(String::as_str));
    let out = match excludes {
        Some(file) => {
            let settings = [("core.excludesFile", file)];
            read_set(
                with.executable,
                with.repository,
                (&settings, &args),
                with.budgets,
                with.cancelled,
            )?
        }
        None => read(
            with.executable,
            with.repository,
            &args,
            &[],
            with.budgets,
            with.cancelled,
        )?,
    };
    parse(&text(out, "status answer")?)
}

fn blob(text: &str) -> Option<GitObjectId> {
    match text.bytes().all(|byte| byte == b'0') {
        true => None,
        false => object_id(text),
    }
}

fn octal(text: &str) -> Result<u32, GitError> {
    u32::from_str_radix(text, 8).map_err(|_not_octal| GitError::Malformed("status mode"))
}

/// One `1 XY sub mH mI mW hH hI path` or `u …` record.
fn entry(record: &str) -> Result<KbEntry, GitError> {
    let bad = || GitError::Malformed("status entry");
    let unmerged = record.starts_with('u');
    let fields = if unmerged { 10 } else { 8 };
    let mut parts = record.splitn(fields + 1, ' ');
    let mut next = || parts.next().ok_or_else(bad);
    let (_kind, state, _sub) = (next()?, next()?, next()?);
    let mut state = state.chars();
    let (staged, open) = (state.next().ok_or_else(bad)?, state.next().ok_or_else(bad)?);
    if unmerged {
        let path = record.splitn(fields + 1, ' ').nth(fields).ok_or_else(bad)?;
        return Ok(KbEntry {
            path: path.to_owned(),
            untracked: false,
            staged: 'U',
            open: 'U',
            head: None,
            index: None,
            head_mode: 0,
            work_mode: 0,
        });
    }
    let (head_mode, _index_mode, work_mode) = (next()?, next()?, next()?);
    let (head, index, path) = (next()?, next()?, next()?);
    Ok(KbEntry {
        path: path.to_owned(),
        untracked: false,
        staged,
        open,
        head: blob(head),
        index: blob(index),
        head_mode: octal(head_mode)?,
        work_mode: octal(work_mode)?,
    })
}

fn parse(out: &str) -> Result<KbLook, GitError> {
    let mut look = KbLook::default();
    for record in out.split('\0').filter(|record| !record.is_empty()) {
        if let Some(oid) = record.strip_prefix("# branch.oid ") {
            look.head = object_id(oid);
        } else if let Some(name) = record.strip_prefix("# branch.head ") {
            look.branch = (name != "(detached)").then(|| name.to_owned());
        } else if record.starts_with('#') || record.starts_with('!') {
            continue;
        } else if let Some(path) = record.strip_prefix("? ") {
            look.entries.push(KbEntry {
                path: path.to_owned(),
                untracked: true,
                staged: '.',
                open: '.',
                head: None,
                index: None,
                head_mode: 0,
                work_mode: 0,
            });
        } else {
            look.entries.push(entry(record)?);
        }
    }
    Ok(look)
}

fn write(
    with: KbAs<'_>,
    settings: &[(&str, &str)],
    args: &[&str],
    input: &[u8],
) -> Result<Vec<u8>, GitError> {
    write_set(
        with.executable,
        with.repository,
        (settings, args),
        input,
        with.budgets,
        with.cancelled,
    )
}

/// Store the files at `paths` as `git add` would, and name their blobs.
pub fn kb_hash_paths(with: KbAs<'_>, paths: &[String]) -> Result<Vec<GitObjectId>, GitError> {
    let mut input = String::new();
    for path in paths {
        input.push_str(path);
        input.push('\n');
    }
    let args = ["hash-object", "-w", "--stdin-paths"];
    let out = write(with, &[], &args, input.as_bytes())?;
    let ids: Vec<_> = text(out, "hash-object answer")?
        .lines()
        .filter_map(object_id)
        .collect();
    match ids.len() == paths.len() {
        true => Ok(ids),
        false => Err(GitError::Malformed("hash-object answer count")),
    }
}

/// Run one `fast-import` stream that ends by asking for the commit's mark.
pub fn kb_fast_import(with: KbAs<'_>, stream: &[u8]) -> Result<GitObjectId, GitError> {
    // `--force`: a writer that stopped here before left its ref behind.
    let args = ["fast-import", "--quiet", "--done", "--force"];
    let out = write(with, &[], &args, stream)?;
    object_id(text(out, "fast-import answer")?.trim_end())
        .ok_or(GitError::Malformed("fast-import answer"))
}

/// Put the work tree's files at `paths` into the shared index.
pub fn kb_index_add(with: KbAs<'_>, paths: &[String]) -> Result<(), GitError> {
    let mut input = Vec::new();
    for path in paths {
        input.extend_from_slice(path.as_bytes());
        input.push(0);
    }
    let args = ["update-index", "--add", "-z", "--stdin"];
    write(with, &[], &args, &input).map(drop)
}

/// Set shared index entries outright: `(mode, blob, path)`, mode 0 to
/// remove.
pub fn kb_index_set(with: KbAs<'_>, entries: &[(u32, String, String)]) -> Result<(), GitError> {
    let mut input = Vec::new();
    for (mode, blob, path) in entries {
        input.extend_from_slice(format!("{mode:o} {blob}\t{path}").as_bytes());
        input.push(0);
    }
    let args = ["update-index", "-z", "--index-info"];
    write(with, &[], &args, &input).map(drop)
}

/// One `update-ref` transaction, logged in the reflog under `why`.
pub fn kb_ref_transaction(with: KbAs<'_>, why: &str, commands: &str) -> Result<(), GitError> {
    let args = ["update-ref", "-m", why, "--stdin"];
    let settings = [("core.logAllRefUpdates", "true")];
    write(with, &settings, &args, commands.as_bytes()).map(drop)
}

/// Enable `core.untrackedCache` in the clone's local config and build the
/// untracked cache in the shared index once under the KB write lock (#1781).
pub fn kb_enable_untracked_cache(with: KbAs<'_>) -> Result<(), GitError> {
    write(
        with,
        &[],
        &["config", "--local", "core.untrackedCache", "true"],
        &[],
    )?;
    write(with, &[], &["update-index", "--untracked-cache"], &[])?;
    write(
        with,
        &[],
        &[
            "status",
            "--porcelain=v2",
            "-z",
            "--untracked-files=normal",
            "--no-renames",
        ],
        &[],
    )
    .map(drop)
}
