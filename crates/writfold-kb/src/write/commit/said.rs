//! What a person reads of commits: the line of a write, and what stays to be
//! said afterwards (`lint`), from files alone.
use super::note::Note;
use super::{SETTING, Setting};
use crate::workspace::{Repo, Workspace};
use std::path::Path;

/// The commit, as `git log --oneline` shortens it.
pub(super) fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

pub(super) fn committed(commit: &str, subject: &str) -> String {
    format!("committed {} {subject}", short(commit))
}

pub(super) fn not_committed(why: &str) -> String {
    format!("written, not committed: {why}")
}

/// A commit that landed on a detached `HEAD`, the ref that keeps it, and the
/// way onto a branch.
pub(super) fn kept(commit: &str, id: &str) -> String {
    format!(
        "committed {} on a detached HEAD, kept as refs/writfold/kept/{id}; to bring it onto a \
         branch: git switch BRANCH && git cherry-pick {}",
        short(commit),
        short(commit)
    )
}

/// The records of the KB that stay: commits kept off a branch, and writes
/// that were committed as a part.
pub(super) fn record(state: &Path, folder: &str, id: &str, line: &str) -> std::io::Result<()> {
    let folder = state.join(folder);
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join(id), line)
}

fn records(state: &Path, folder: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(state.join(folder)) else {
        return Vec::new();
    };
    let mut lines: Vec<String> = entries
        .filter_map(std::result::Result::ok)
        .filter_map(|entry| crate::files::text(entry.path()).ok())
        .collect();
    lines.sort();
    lines
}

/// What `lint` says of this KB's commits, one line each.
pub fn standing(ws: &Workspace) -> Vec<String> {
    let Some(repo) = &ws.repo else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    match super::setting(ws) {
        Setting::Refused(why) => {
            lines.push(format!("{SETTING} is read as commit = \"none\": {why}"))
        }
        Setting::Off
            if repo.prefix.is_empty() && !ws.root.join(SETTING).exists() && first(repo) =>
        {
            lines.push(format!(
                "writes are not committed by Writfold; where this repository holds the KB alone, \
                 {SETTING} with schema = \"{}\" and commit = \"each-write\" has each write \
                 committed (run `writfold kb migrate`)",
                crate::workspace::SETTING_SCHEMA
            ));
        }
        Setting::Off | Setting::EachWrite => {}
    }
    lines.extend(unfinished(ws));
    lines
}

/// Whether the setting was not offered on this clone before; it is offered
/// once.
fn first(repo: &Repo) -> bool {
    let state = repo.git_dir.join("writfold");
    std::fs::create_dir_all(&state).is_ok()
        && std::fs::File::create_new(state.join("commit-offered")).is_ok()
}

/// Writes that are not committed, parts, and commits kept off a branch:
/// what `brief` names too.
pub fn unfinished(ws: &Workspace) -> Vec<String> {
    let Some(repo) = &ws.repo else {
        return Vec::new();
    };
    let state = repo.git_dir.join("writfold");
    let mut lines = Vec::new();
    for note in Note::all(&state) {
        let paths: Vec<&str> = note.paths.iter().map(|one| one.path.as_str()).collect();
        let why = note.left.as_deref().unwrap_or("not yet");
        lines.push(format!(
            "written, not committed ({why}): {} {}",
            note.verb,
            paths.join(", ")
        ));
    }
    lines.extend(records(&state, "parts"));
    lines.extend(records(&state, "kept"));
    lines
}
