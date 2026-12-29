//! A seat: the agent session and the work tree a verb or a hook runs for,
//! and the local current-run pointers a seat reads and writes.
//!
//! Under `<KB git dir>/writfold/`:
//!
//! ```text
//! current-run                  the shared pointer: the run last made current on this clone
//! current-run.d/session-<id>   one session's pointer
//! current-run.d/tree-<16 hex>  one work tree's pointer (line 2 names the tree)
//! ```
//!
//! Each holds a run ID on its first line. The session is the hook event's
//! `session_id`, else `$WRITFOLD_SESSION`; the work tree is the one
//! enclosing the working directory (for a guarded command, the directory
//! it acts in), unless that is the KB's own work tree, which has only the
//! shared pointer. Which pointer decides, and which are written, is
//! [`writfold_core::pointer`] (proved); whether the shared one applies to
//! a repository is [`crate::declared::applies`]. This module reads and writes the
//! files. The pointers are local and untracked: deleting any of them only
//! moves a seat to the next, less specific one.
use crate::error::Result;
use crate::workspace::{Workspace, find_repo};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use writfold_core::pointer::{self, Level, Pointer};
use writfold_runtime::fs::{Keep, replace};

/// The directory of the session and work-tree pointers.
pub const DIR: &str = "current-run.d";
/// The directory of local run-to-worktree bindings (#1783).
pub const WORKTREES_DIR: &str = "worktrees";
/// The shared pointer's file.
pub const SHARED: &str = "current-run";
/// The variable a session's ID reaches verbs under.
pub const SESSION_ENV: &str = "WRITFOLD_SESSION";

/// Host-vouched author witness passed from an in-process harness call (#1847).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostWitness {
    pub witness: writfold_core::author::Witness,
    pub session: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
}

/// Who is asking: a session, a work tree, both or neither.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seat {
    pub session: Option<String>,
    /// The canonical top of the work tree, when it is not the KB's own.
    pub tree: Option<PathBuf>,
    /// Host-vouched witness for in-process harness calls (`None` for CLI).
    pub witness: Option<HostWitness>,
}

/// The run a seat's pointers name, and the pointer that decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub id: String,
    /// `session`, `tree` or `shared`.
    pub level: &'static str,
}

/// A usable session ID, or `None`.
pub fn session_id(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|id| crate::draft::valid_session(id))
        .map(str::to_owned)
}

/// The session `$WRITFOLD_SESSION` names, when it is a session ID. Read
/// by the binary, never by the library: a test run inside a session is
/// not that session.
pub fn session_from_env() -> Option<String> {
    session_id(std::env::var(SESSION_ENV).ok().as_deref())
}

/// The work tree enclosing `dir`, unless it is the KB's own.
pub fn tree_of(kb_tree: Option<&Path>, dir: &Path) -> Option<PathBuf> {
    let repo = find_repo(dir).ok().flatten()?;
    let top = std::fs::canonicalize(&repo.work_tree).unwrap_or(repo.work_tree);
    let own = kb_tree.map(|t| std::fs::canonicalize(t).unwrap_or_else(|_| t.to_path_buf()));
    (own.as_deref() != Some(top.as_path())).then_some(top)
}

impl Seat {
    /// The seat of `session` working in `dir`.
    pub fn at(ws: &Workspace, session: Option<String>, dir: &Path) -> Self {
        let kb_tree = ws.repo.as_ref().map(|r| r.work_tree.as_path());
        Self {
            session,
            tree: tree_of(kb_tree, dir),
            witness: None,
        }
    }

    /// This seat's session, acting in `dir`.
    pub fn moved_to(&self, ws: &Workspace, dir: &Path) -> Self {
        let mut seat = Self::at(ws, self.session.clone(), dir);
        seat.witness = self.witness.clone();
        seat
    }

    /// `session s-1, work tree /w/repo, and the shared pointer`.
    pub fn describe(&self) -> String {
        let mut said = Vec::new();
        if let Some(id) = &self.session {
            said.push(format!("session {id}"));
        }
        if let Some(tree) = &self.tree {
            said.push(format!("work tree {}", tree.display()));
        }
        said.push("the shared pointer".into());
        said.join(", ")
    }

    fn session_file(&self, state: &Path) -> Option<PathBuf> {
        let id = self.session.as_deref()?;
        Some(state.join(DIR).join(format!("session-{id}")))
    }

    fn tree_file(&self, state: &Path) -> Option<PathBuf> {
        let tree = self.tree.as_deref()?;
        let digest = Sha256::digest(tree.to_string_lossy().as_bytes());
        let hex = crate::hex::hex(&digest);
        Some(
            state
                .join(DIR)
                .join(format!("tree-{}", hex.get(..16).unwrap_or(&hex))),
        )
    }
}

/// The run ID a pointer file names, if it is set.
fn first_line(text: &str) -> Option<&str> {
    let id = text.lines().next()?.trim();
    (!id.is_empty()).then_some(id)
}

fn named(file: &Path) -> Option<String> {
    first_line(&crate::files::text(file).ok()?).map(str::to_owned)
}

/// A manifest ID need not fit the pointer's single, trimmed line. Never
/// write one that the reader would interpret as another run (or unset).
pub fn pointer_line(id: &str) -> Result<String> {
    let line = format!("{id}\n");
    if first_line(&line) != Some(id) {
        return Err(crate::error::KbError::Refused(format!(
            "run ID {id:?} cannot be stored in a current-run pointer"
        )));
    }
    Ok(line)
}

/// Find the KB-relative directory of run `id` on disk (#1825): checks
/// `runs/<YYYY-MM>/<id>` first (when `id` carries a readable date), then
/// legacy `runs/<id>`.
pub fn find_run_dir(root: &Path, id: &str) -> Option<String> {
    if id.contains(['/', '\\']) || matches!(id, "" | "." | "..") {
        return None;
    }
    if let Some(month_dir) = crate::layout::new_run_dir(id)
        && root.join(&month_dir).symlink_metadata().is_ok()
    {
        return Some(month_dir);
    }
    let flat = format!("runs/{id}");
    root.join(&flat).symlink_metadata().is_ok().then_some(flat)
}

/// The KB-relative directory of run `id`: its found location on disk, or
/// `runs/<id>` when absent.
pub fn run_dir(root: &Path, id: &str) -> String {
    find_run_dir(root, id).unwrap_or_else(|| format!("runs/{id}"))
}

/// Every run directory under `root/runs/`: `(run_id, kb_relative_dir)`, sorted
/// by directory, covering both `runs/<YYYY-MM>/<id>` (#1825) and legacy
/// `runs/<id>`.
pub fn list_run_dirs(root: &Path) -> std::io::Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root.join("runs"))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || !entry.path().is_dir() {
            continue;
        }
        if crate::layout::is_month(&name) && !entry.path().join("manifest.json").is_file() {
            for child in std::fs::read_dir(entry.path())? {
                let child = child?;
                let id = child.file_name().to_string_lossy().into_owned();
                if !id.starts_with('.') && child.path().is_dir() {
                    out.push((id.clone(), format!("runs/{name}/{id}")));
                }
            }
        } else {
            out.push((name.clone(), format!("runs/{name}")));
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    Ok(out)
}

/// How the run `id` reads from the KB's files: gone without a manifest,
/// closed when the sidecar (else the manifest) says so, else open.
fn standing(root: &Path, id: &str) -> Pointer {
    let Some(rel) = find_run_dir(root, id) else {
        return Pointer::Gone;
    };
    let dir = root.join(rel);
    if !dir.join("manifest.json").is_file() {
        return Pointer::Gone;
    }
    let state = |file: &str| {
        let text = crate::files::text(dir.join(file)).ok()?;
        let value: serde_json::Value = serde_json::from_str(&text).ok()?;
        value.get("state")?.as_str().map(str::to_owned)
    };
    match state(crate::layout::SIDECAR).or_else(|| state("manifest.json")) {
        Some(word) if word == "closed" => Pointer::Closed,
        _ => Pointer::Open,
    }
}

/// The seat's three pointers, most specific first.
fn pointers(state: &Path, seat: &Seat) -> [Option<String>; 3] {
    [
        seat.session_file(state).and_then(|f| named(&f)),
        seat.tree_file(state).and_then(|f| named(&f)),
        named(&state.join(SHARED)),
    ]
}

fn read(root: &Path, id: &Option<String>) -> Pointer {
    id.as_deref()
        .map_or(Pointer::Unset, |id| standing(root, id))
}

/// The seat's current run: the most specific pointer that is set, and
/// whether the run it names is open.
pub fn current(ws: &Workspace, seat: &Seat) -> Option<(Found, bool)> {
    current_following(ws, seat, &|_| true)
}

/// [`current`], where the shared pointer counts only when `follows` its
/// run into the seat's place ([`crate::declared::applies`]); else it reads as
/// unset.
pub fn current_following(
    ws: &Workspace,
    seat: &Seat,
    follows: &dyn Fn(&str) -> bool,
) -> Option<(Found, bool)> {
    let state = ws.repo.as_ref()?.git_dir.join("writfold");
    let [session, tree, shared] = pointers(&state, seat);
    let shared = shared.filter(|id| follows(id));
    let read = [
        read(&ws.root, &session),
        read(&ws.root, &tree),
        read(&ws.root, &shared),
    ];
    let open = pointer::open(&read[0], &read[1], &read[2]);
    let (id, level) = match pointer::level(&read[0], &read[1], &read[2])? {
        Level::Session => (session, "session"),
        Level::Tree => (tree, "tree"),
        Level::Shared => (shared, "shared"),
    };
    Some((Found { id: id?, level }, open))
}

fn write(file: &Path, text: &str) -> Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    Ok(replace(file, text.as_bytes(), Keep::Durable)?)
}

/// Make `id` the seat's current run: its session's pointer, its work
/// tree's, and the shared one ([`pointer::writes`]). The most specific is
/// written first, so a crash part-way leaves the seat itself reading the
/// new run and at worst a less specific pointer on the earlier one.
pub fn make_current(state: &Path, seat: &Seat, id: &str) -> Result<()> {
    let line = pointer_line(id)?;
    std::fs::create_dir_all(state)?;
    let which = pointer::writes(seat.session.is_some(), seat.tree.is_some());
    if which.session
        && let Some(file) = seat.session_file(state)
    {
        write(&file, &line)?;
    }
    if which.tree
        && let (Some(file), Some(tree)) = (seat.tree_file(state), &seat.tree)
    {
        write(&file, &format!("{line}{}\n", tree.display()))?;
    }
    if which.shared {
        write(&state.join(SHARED), &line)?;
    }
    Ok(())
}

/// The local work-tree path bound to run `id` on this clone
/// (`<git dir>/writfold/worktrees/<id>`), if any (#1783).
pub fn run_worktree(ws: &Workspace, id: &str) -> Option<String> {
    if id.contains(['/', '\\']) || matches!(id, "" | "." | "..") {
        return None;
    }
    let state = ws.repo.as_ref()?.git_dir.join("writfold");
    named(&state.join(WORKTREES_DIR).join(id))
}

/// Record the local work-tree path for run `id` under
/// `<git dir>/writfold/worktrees/<id>` (#1783).
pub fn set_run_worktree(state: &Path, id: &str, worktree: &str) -> Result<()> {
    if id.contains(['/', '\\']) || matches!(id, "" | "." | "..") {
        return Err(crate::error::KbError::Refused(format!(
            "run ID {id:?} cannot be stored as a worktree binding"
        )));
    }
    let line = format!("{}\n", worktree.trim());
    write(&state.join(WORKTREES_DIR).join(id), &line)
}
