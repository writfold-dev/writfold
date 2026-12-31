//! What a `commit` call would make, found before the operator is asked
//! (#853). The configuration is read first: nothing that could run a
//! program of the work tree is run until that is ruled out.
use super::git::{Git, runnable};
use crate::tools::landed;
use std::path::{Component, Path, PathBuf};
use writfold_core::native::{commit::Place, run::Landed};
use writfold_harness::event::PlannedCommit;
use writfold_harness_view::inert::{Rule, written};
use writfold_runtime::git::host;

/// The hooks a commit and a new branch would run.
const HOOKS: [&str; 6] = [
    "pre-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "post-checkout",
    "reference-transaction",
];

/// The arguments of a `commit` call.
pub struct Asked {
    pub message: String,
    pub paths: Vec<String>,
    pub branch: Option<String>,
}

pub fn asked(args: &str) -> Option<Asked> {
    let value: serde_json::Value = serde_json::from_str(args).ok()?;
    let paths = (value["paths"].as_array()?.iter())
        .map(|path| path.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()?;
    Some(Asked {
        message: value["message"].as_str()?.to_owned(),
        paths,
        branch: value["branch"].as_str().map(str::to_owned),
    })
}

pub(super) fn empty(barred: String) -> PlannedCommit {
    PlannedCommit {
        folder: None,
        branch: None,
        fresh: None,
        parent: None,
        places: Vec::new(),
        files: Vec::new(),
        hooks: Vec::new(),
        barred: Some(barred),
        made: None,
        push: None,
        forward: None,
        proposal: None,
    }
}

/// What the call would make, the changes counted from the commit `since`: what the new
/// commit will hold where its parent is not the tree's HEAD.
pub fn plan_since(git: &mut Git, kb: &Path, asked: &Asked, since: &str) -> PlannedCommit {
    planned(git, kb, asked, since).unwrap_or_else(empty)
}

fn planned(git: &mut Git, kb: &Path, asked: &Asked, since: &str) -> Result<PlannedCommit, String> {
    let tree = std::fs::canonicalize(git.at)
        .map_err(|why| format!("the work tree cannot be read: {why}"))?;
    let top = git.run(&["rev-parse", "--show-toplevel"])?;
    let top_line = top.line();
    if !top.ok || top_line.is_empty() {
        return Err("the work tree is not in a Git repository".to_owned());
    }
    let top = PathBuf::from(top_line);
    let entries = git.silence()?;
    configured(git, &top, &entries)?;
    let kb = std::fs::canonicalize(kb).unwrap_or_else(|_| kb.to_path_buf());
    let head = git.run(&["rev-parse", "-q", "--verify", "HEAD"])?;
    let parent = head.ok.then(|| head.line());
    let on = git.run(&["symbolic-ref", "-q", "--short", "HEAD"])?;
    let mut branch = on.ok.then(|| on.line());
    let fresh = match &asked.branch {
        None => None,
        Some(name) => {
            let checked = git.run(&["check-ref-format", "--branch", name])?;
            let held = format!("refs/heads/{name}");
            let exists = git.run(&["show-ref", "--verify", "-q", &held])?.ok;
            branch = Some(name.clone());
            let formed = checked.ok && checked.line() == *name && !name.starts_with('-');
            Some((formed, exists))
        }
    };
    let mut places: Vec<Place> = (asked.paths.iter())
        .map(|path| place(git, &tree, &kb, path))
        .collect::<Result<_, _>>()?;
    for path in &asked.paths {
        if names_a_submodule(git, &tree, path)? {
            let path = crate::quoted::quoted(path);
            return Err(format!(
                "{path} is a submodule: commit does not take one; next: commit it with your own git"
            ));
        }
    }
    let mut files = Vec::new();
    if places.iter().all(|place| *place == Place::Inside) && !places.is_empty() {
        files = changed(git, parent.is_some().then_some(since), &asked.paths)?;
        if let Some(why) = elsewhere(&tree, &asked.paths, &files) {
            return Err(why);
        }
        if files.is_empty() {
            return Err("nothing to commit under these paths".to_owned());
        }
        // A folder names every change under it: each is classified too.
        let reserved =
            |(path, _): &(String, String)| landed(Path::new(path), &tree, &kb) == Landed::Reserved;
        if files.iter().any(reserved) {
            places.push(Place::Reserved);
        }
    }
    let hooks_at = git.hooks_dir()?;
    let hooks = (HOOKS.iter())
        .filter(|name| runnable(&hooks_at.join(name)))
        .map(|name| (*name).to_owned())
        .chain(git.silenced().map(|name| format!("{name} (configured)")))
        .collect();
    Ok(PlannedCommit {
        folder: None,
        branch,
        fresh,
        parent,
        places,
        files,
        hooks,
        barred: None,
        made: None,
        push: None,
        forward: None,
        proposal: None,
    })
}

/// The step of a plan's refusal as a child can take it: only the operator
/// adds a work folder (#1585).
pub(super) fn for_a_child(barred: &mut Option<String>) {
    if let Some(why) = barred
        && let Some((head, rest)) = why.split_once("; next: the operator types /work ")
        && let Some((repository, _)) = rest.split_once(", then ")
    {
        *why = format!(
            "{head}; next: say in your report that {repository} has to be a work folder: only the operator can add one"
        );
    }
}

/// Why a commit that names a repository of its own inside this one, or a
/// file of one, is not made here: it is committed there, and the step is named
/// (#1337).
fn elsewhere(tree: &Path, paths: &[String], files: &[(String, String)]) -> Option<String> {
    // The nearest repository at or above a path, below the tree.
    let holder = |path: &String| {
        let at = flat(tree, path);
        let above = at.ancestors();
        let inside = above.take_while(|above| *above != tree && above.starts_with(tree));
        let held = inside
            .into_iter()
            .find(|above| above.join(".git").exists())?;
        let held = std::fs::canonicalize(held).ok()?;
        Some((held, at))
    };
    let kept_here = |at: &Path| {
        files
            .iter()
            .any(|(file, _)| tree.join(file).starts_with(at))
    };
    let mut theirs = (paths.iter().filter_map(holder)).filter(|(_, at)| !kept_here(at));
    let (nested, first) = theirs.next()?;
    // A name of the tree is shown with nothing in it that draws as other text.
    let shown = |path: &Path| written(Rule::Whole, &path.display().to_string());
    let full: Vec<String> = std::iter::once(first)
        .chain(theirs.filter(|(held, _)| *held == nested).map(|(_, at)| at))
        .map(|at| shown(&at))
        .collect();
    Some(format!(
        "{} is a repository of its own, committed apart; next: the operator types /work {}, then call commit with these full paths and no others: {}",
        shown(nested.strip_prefix(tree).unwrap_or(&nested)),
        shown(&nested),
        full.join(", ")
    ))
}

/// Whether `path` itself is recorded as a submodule.
fn names_a_submodule(git: &Git, tree: &Path, path: &str) -> Result<bool, String> {
    let at = flat(tree, path);
    if !at.starts_with(tree) {
        return Ok(false);
    }
    let listed = git.run(&["ls-files", "-s", "-z", "--", path])?;
    Ok((listed.fields().iter())
        .filter(|entry| entry.starts_with("160000 "))
        .filter_map(|entry| entry.split_once('\t'))
        .any(|(_, name)| flat(tree, name) == at))
}

/// `path` with `.` and `..` resolved by name, under `tree`.
fn flat(tree: &Path, path: &str) -> PathBuf {
    let mut out = tree.to_path_buf();
    for part in Path::new(path).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::RootDir | Component::Prefix(_) => out = PathBuf::from("/"),
            Component::Normal(name) => out.push(name),
        }
    }
    out
}

fn place(git: &Git, tree: &Path, kb: &Path, path: &str) -> Result<Place, String> {
    let at = flat(tree, path);
    // The folders above it, links followed: a link out of the tree is out.
    let above = (at.ancestors().skip(1))
        .find_map(|above| std::fs::canonicalize(above).ok())
        .unwrap_or_default();
    if !at.starts_with(tree) || (at != *tree && !above.starts_with(tree)) {
        return Ok(Place::Outside);
    }
    let within = at.strip_prefix(tree).unwrap_or(&at);
    if at != *tree && landed(within, tree, kb) == Landed::Reserved {
        return Ok(Place::Reserved);
    }
    if std::fs::symlink_metadata(&at).is_ok() {
        return Ok(Place::Inside);
    }
    let tracked = git.run(&[
        "ls-files",
        "--with-tree=HEAD",
        "--error-unmatch",
        "--",
        path,
    ])?;
    Ok(if tracked.ok {
        Place::Inside
    } else {
        Place::Missing
    })
}

/// Each file a commit of `paths` would hold, with its added and removed
/// lines, sorted by path.
fn changed(
    git: &Git,
    since: Option<&str>,
    paths: &[String],
) -> Result<Vec<(String, String)>, String> {
    let with = |head: &[&str]| -> Vec<String> {
        (head.iter().map(|arg| (*arg).to_owned()))
            .chain(std::iter::once("--".to_owned()))
            .chain(paths.iter().cloned())
            .collect()
    };
    let mut files = std::collections::BTreeMap::new();
    if let Some(since) = since {
        let diff = git.run(&with(&[
            "diff",
            "--numstat",
            "-z",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            // A submodule's own `ignore` would otherwise hold, and Git
            // would look into it, running what its configuration names.
            "--ignore-submodules=all",
            "--relative",
            since,
        ]))?;
        if !diff.ok {
            return Err(format!("git diff failed: {}", diff.err));
        }
        for row in diff.fields() {
            let mut parts = row.splitn(3, '\t');
            let (Some(added), Some(removed), Some(path)) =
                (parts.next(), parts.next(), parts.next())
            else {
                return Err("git diff answered in a form that is not read".to_owned());
            };
            let lines = match added {
                "-" => "binary".to_owned(),
                _ => format!("+{added} -{removed}"),
            };
            files.insert(path.to_owned(), lines);
        }
    }
    let cached: &[&str] = if since.is_some() {
        &["ls-files", "-z", "--others", "--exclude-standard"]
    } else {
        &[
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--cached",
        ]
    };
    let new = git.run(&with(cached))?;
    if !new.ok {
        return Err(format!("git ls-files failed: {}", new.err));
    }
    for path in new.fields() {
        let lines = untracked(&git.at.join(&path));
        files.insert(path, lines);
    }
    // A repository inside the tree is its own: `git add` would look into it.
    files.retain(|path, _| !is_repository(&git.at.join(path)));
    Ok(files.into_iter().collect())
}

/// What a new file adds, as Git would take it: a link is the path it
/// holds, and is not followed.
fn untracked(at: &Path) -> String {
    use std::os::unix::ffi::OsStringExt as _;
    let held = match std::fs::read_link(at) {
        Ok(to) => Ok(to.into_os_string().into_vec()),
        Err(_) => {
            writfold_runtime::fs::open_regular_file_unlinked(at).and_then(crate::tools::all_of)
        }
    };
    held.map_or_else(
        |_| "new".to_owned(),
        |bytes| match std::str::from_utf8(&bytes) {
            Ok(text) => format!("+{} -0", text.lines().count()),
            Err(_) => "binary".to_owned(),
        },
    )
}

fn is_repository(at: &Path) -> bool {
    std::fs::symlink_metadata(at).is_ok_and(|meta| meta.is_dir()) && at.join(".git").exists()
}

/// Refuse when the Git configuration would run a program that a session can
/// write: it would run outside the sandbox.
pub(super) fn configured(git: &Git, top: &Path, fields: &[String]) -> Result<(), String> {
    use writfold_runtime::git::start::Programs;
    let programs = crate::filters::programs();
    if programs == Programs::Unchecked {
        return Ok(());
    }
    let after_sandbox = programs == Programs::CheckedAfterSandbox;
    host::configured(top, fields, &git.program.search, after_sandbox)
}
