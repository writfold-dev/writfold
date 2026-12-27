//! The tree state a shell call is compared across (RFC
//! 2026-12-19-shell-written-files): for each repository the call acts in,
//! the `HEAD` commit and, for each path `git status` lists (changed
//! against the commit, or untracked and not ignored), its size, its
//! modification time in nanoseconds and its mode. No file contents are
//! read. [`take`] asks git once per repository within a deadline; the
//! state a `pre-tool-use` site takes is kept at
//! `<KB Git directory>/writfold/trees/<session>/<call>.json`, mode 0600,
//! and removed by whichever site reports the call's end. The comparison
//! ([`changed`]) is pure and tested.
use crate::workspace::{CANCELLED, GitTool, Workspace, find_repo};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;
use writfold_domain::ByteCount;
use writfold_runtime::git::{GitBudgets, kb_status};

pub const SCHEMA: &str = "writfold-tree/1";
/// The directory of states, under `<KB Git directory>/writfold/`.
pub const DIR: &str = "trees";
/// The most changed paths kept for one repository; past it the state is
/// not taken and the call's report is `unknown`.
const MOST: usize = 20_000;
/// The most repositories one call's state covers.
pub const REPOS: usize = 4;
/// What git is given to answer, per repository.
const ASK: Duration = Duration::from_millis(2_000);

/// A path's size, modification time (ns) and mode; all zero for a path
/// that is listed but gone (a deletion).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Stat(pub u64, pub i64, pub u32);

/// One repository's state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Repo {
    pub top: PathBuf,
    pub head: String,
    pub files: BTreeMap<String, Stat>,
}

/// The state of a call: the repositories, and how long the session's
/// ledger was when it was taken (what a ledger line since then is a write
/// made while the call ran).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct State {
    pub ledger: u64,
    pub repos: Vec<Repo>,
}

/// The nearest directory at or above `dir` that holds `.git`.
pub fn top_of(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|d| d.join(".git").exists())
        .map(Path::to_path_buf)
}

fn stat(top: &Path, rel: &str) -> Stat {
    match std::fs::symlink_metadata(top.join(rel)) {
        Ok(m) => Stat(
            m.len(),
            m.mtime()
                .saturating_mul(1_000_000_000)
                .saturating_add(m.mtime_nsec()),
            m.mode(),
        ),
        Err(_) => Stat(0, 0, 0),
    }
}

fn budgets() -> Option<GitBudgets> {
    let bytes = |n: u64| ByteCount::new(n).ok();
    Some(GitBudgets::new(
        bytes(64 << 20)?,
        bytes(1 << 16)?,
        bytes(1 << 20)?,
        ASK,
    ))
}

/// The state of each repository at `tops`; `None` when git, a repository
/// or the cap fails: the state is then not taken (the report is
/// `unknown`), never a partial one.
pub fn take(tops: &[PathBuf]) -> Option<Vec<Repo>> {
    let tool = GitTool::locate().ok()?;
    let git = tool.admit().ok()?;
    let budgets = budgets()?;
    let mut out = Vec::new();
    for top in tops.iter().take(REPOS) {
        let repo = find_repo(top).ok().flatten()?;
        let status = kb_status(&git, repo.reads(), ".", budgets, &CANCELLED).ok()?;
        if status.dirty.len() > MOST {
            return None;
        }
        let files = (status.dirty.iter())
            .map(|d| (d.path.clone(), stat(top, &d.path)))
            .collect();
        let head = status.head.map(|h| h.as_str().to_owned());
        out.push(Repo {
            top: top.clone(),
            head: head.unwrap_or_default(),
            files,
        });
    }
    Some(out)
}

/// The paths of `after` that `before` did not list, or listed with
/// another size, time or mode. A path listed before and not after is
/// clean now (committed or restored) and is left out.
pub fn changed(before: &Repo, after: &Repo) -> Vec<String> {
    (after.files.iter())
        .filter(|(path, now)| before.files.get(*path) != Some(*now))
        .map(|(path, _)| path.clone())
        .collect()
}

fn id(text: &str) -> String {
    (text.chars())
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .take(80)
        .collect()
}

/// The state file of a call: `None` for a session or call that is not
/// an ID, or a KB not under Git.
pub fn path(ws: &Workspace, session: &str, call: &str) -> Option<PathBuf> {
    let session = crate::workspace::seat::session_id(Some(session))?;
    let call = id(call);
    if call.is_empty() {
        return None;
    }
    let git = &ws.repo.as_ref()?.git_dir;
    Some(
        git.join("writfold")
            .join(DIR)
            .join(session)
            .join(format!("{call}.json")),
    )
}

fn repo_json(r: &Repo) -> Value {
    let files: Map<String, Value> = (r.files.iter())
        .map(|(p, s)| (p.clone(), json!([s.0, s.1, s.2])))
        .collect();
    json!({"top": r.top, "head": r.head, "files": files})
}

/// Keep a call's state, mode 0600.
pub fn store(file: &Path, state: &State, at: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let repos: Vec<Value> = state.repos.iter().map(repo_json).collect();
    let body = json!({"schema": SCHEMA, "at": at, "ledger": state.ledger, "repos": repos});
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(file)?;
    f.write_all(body.to_string().as_bytes())
}

fn stat_of(v: &Value) -> Option<Stat> {
    Some(Stat(
        v[0].as_u64()?,
        v[1].as_i64()?,
        u32::try_from(v[2].as_u64()?).ok()?,
    ))
}

fn repo_of(v: &Value) -> Option<Repo> {
    let files = v["files"].as_object()?;
    Some(Repo {
        top: PathBuf::from(v["top"].as_str()?),
        head: v["head"].as_str()?.to_owned(),
        files: files
            .iter()
            .map(|(p, s)| Some((p.clone(), stat_of(s)?)))
            .collect::<Option<_>>()?,
    })
}

/// A call's state as read; `None` when there is none or it does not
/// parse (the report is then `unknown`).
pub fn load(file: &Path) -> Option<State> {
    let v: Value = serde_json::from_slice(&crate::files::bytes(file).ok()?).ok()?;
    if v["schema"] != SCHEMA {
        return None;
    }
    Some(State {
        ledger: v["ledger"].as_u64()?,
        repos: (v["repos"].as_array()?.iter())
            .map(repo_of)
            .collect::<Option<_>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(files: &[(&str, Stat)]) -> Repo {
        Repo {
            top: PathBuf::from("/r"),
            head: "h".into(),
            files: files.iter().map(|(p, s)| ((*p).to_owned(), *s)).collect(),
        }
    }

    #[test]
    fn a_new_or_altered_path_is_changed_and_a_cleaned_one_is_not() {
        let (a, b) = (Stat(1, 10, 0o644), Stat(2, 10, 0o644));
        let before = repo(&[("kept", a), ("size", a), ("gone", a)]);
        let after = repo(&[("kept", a), ("size", b), ("new", a)]);
        assert_eq!(changed(&before, &after), ["new", "size"]);
    }

    #[test]
    fn a_time_or_a_mode_alone_is_a_change() {
        let before = repo(&[("t", Stat(1, 10, 0o644)), ("m", Stat(1, 10, 0o644))]);
        let after = repo(&[("t", Stat(1, 11, 0o644)), ("m", Stat(1, 10, 0o755))]);
        assert_eq!(changed(&before, &after), ["m", "t"]);
    }

    #[test]
    fn a_state_round_trips_and_a_foreign_file_does_not_load() -> Result<(), String> {
        let dir = writfold_runtime::testdir::Dir::new("tree-state").map_err(|e| e.to_string())?;
        let file = dir.path().join("a").join("c1.json");
        let state = State {
            ledger: 7,
            repos: vec![repo(&[("x", Stat(3, 4, 5))])],
        };
        store(&file, &state, "t").map_err(|e| e.to_string())?;
        assert_eq!(load(&file), Some(state));
        std::fs::write(&file, "{\"schema\":\"other\"}").map_err(|e| e.to_string())?;
        assert_eq!(load(&file), None);
        Ok(())
    }
}
