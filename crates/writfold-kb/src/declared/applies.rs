//! Whether the clone's shared pointer applies where a seat works (#1582).
//! One KB can serve several projects, and the shared pointer names the run
//! last made current on this clone, whatever its project. It is followed
//! into a repository only when the run is about it: the run names no
//! project, or an asset of its project names the repository. A pointer of
//! the work tree or of the session was set here on purpose and is followed
//! as it is.
use crate::workspace::seat::Seat;
use crate::workspace::{Workspace, find_repo};
use serde_json::Value;
use std::path::Path;
use writfold_runtime::fs::read_file_to_string;

/// The run a session takes as its own: its seat's current run under the
/// `#1582` rule (a repository no asset names does not follow a project run).
pub fn current_in(ws: &Workspace) -> Option<String> {
    let seat = &ws.seat;
    let found = crate::workspace::seat::current_following(ws, seat, &|id| about(ws, seat, id));
    found.map(|(found, _)| found.id)
}

/// The run a guard, gate verb, or checkpoint takes in `seat` (#1612): the
/// shared pointer is refused only when an asset names the repository and
/// the run's project is another project.
pub fn current_known(ws: &Workspace, seat: &Seat) -> Option<(crate::workspace::seat::Found, bool)> {
    crate::workspace::seat::current_following(ws, seat, &|id| not_another_project(ws, seat, id))
}

/// Whether the shared pointer to run `id` applies in `seat` for guards,
/// gate verbs, and checkpoints (#1612): false only when an asset names the
/// repository, the run names a project, and none of the asset's projects is
/// that project.
pub fn not_another_project(ws: &Workspace, seat: &Seat, id: &str) -> bool {
    let Some(project) = project(ws, id) else {
        return true;
    };
    let Some(owners) = owners(ws, seat) else {
        return true;
    };
    owners.is_empty() || owners.contains(&project)
}

/// One line naming the shared-pointer run refused in `seat` because this
/// repository is known to be another project's (#1612), naming both the run
/// and `writfold kb resume RUN --here`.
pub fn another_project_at(ws: &Workspace, seat: &Seat) -> Option<String> {
    let (found, _) = crate::workspace::seat::current_following(ws, seat, &|_| true)?;
    let project = project(ws, &found.id).filter(|_| found.level == "shared")?;
    let owners = owners(ws, seat)?;
    let other = owners.first().filter(|_| !owners.contains(&project))?;
    let id = found.id;
    Some(format!(
        "no current run: shared pointer names run {id} ({project}), and this repository is an asset of {other}; start a run here with --new-run --project {other} --task T, or take it on purpose: writfold kb resume {id} --here"
    ))
}

/// One line saying which run the seat did not take, why, and how to take
/// it on purpose; none when no run was passed over.
pub fn not_taken(ws: &Workspace, seat: &Seat) -> Option<String> {
    let (found, _) = crate::workspace::seat::current_following(ws, seat, &|_| true)?;
    (found.level == "shared" && !about(ws, seat, &found.id)).then(|| passed(ws, &found.id))
}

/// The line for the run `id`, which is not [`about`] the seat's place.
pub fn passed(ws: &Workspace, id: &str) -> String {
    let project = project(ws, id).unwrap_or_default();
    format!(
        "run {id} ({project}) was not taken: no asset of {project} names this repository; to take it on purpose: writfold kb resume {id} --here"
    )
}

/// Whether the run `id` is about the place of `seat`: a run with no project,
/// a place with no repository of its own, or an asset of the run's project
/// naming that repository.
pub fn about(ws: &Workspace, seat: &Seat, id: &str) -> bool {
    let Some(project) = project(ws, id) else {
        return true;
    };
    owners(ws, seat).is_none_or(|owners| owners.contains(&project))
}

/// Why a checkpoint that names no run writes nothing: the shared pointer
/// alone gives it a run, and the repository is known to be another
/// project's. A repository no asset names is not known to be anyone's.
pub fn another_project(ws: &Workspace) -> Option<String> {
    let seat = &ws.seat;
    let (found, _) = crate::workspace::seat::current(ws, seat)?;
    let project = project(ws, &found.id).filter(|_| found.level == "shared")?;
    let owners = owners(ws, seat)?;
    let other = owners.first().filter(|_| !owners.contains(&project))?;
    let id = found.id;
    Some(format!(
        "run {id} is of {project}, and this repository is an asset of {other}: nothing was written; start a run here with --new-run --project {other} --task T, write into that one with --run {id}, or take it on purpose: writfold kb resume {id} --here"
    ))
}

/// The projects whose assets name the repository `seat` works in, none for
/// a repository no asset names. No answer for a seat with no work tree of
/// its own (the KB's, or a folder that is no repository).
fn owners(ws: &Workspace, seat: &Seat) -> Option<Vec<String>> {
    let tree = seat.tree.as_ref()?;
    let Ok(Some(repo)) = find_repo(tree) else {
        return Some(Vec::new());
    };
    // A linked work tree of the KB's repository is the KB.
    let common = |git_dir: &Path| {
        let dir = crate::stale::repos::common_dir(git_dir);
        std::fs::canonicalize(&dir).unwrap_or(dir)
    };
    if let Some(kb) = &ws.repo
        && common(&kb.git_dir) == common(&repo.git_dir)
    {
        return None;
    }
    let origin = crate::declared::origin(&ws.root, &repo.git_dir)
        .and_then(|url| crate::declared::last_two(&url));
    Some(origin.map_or_else(Vec::new, |origin| projects(&ws.root, &origin)))
}

fn json(file: &Path) -> Option<Value> {
    serde_json::from_str(&read_file_to_string(file).ok()?).ok()
}

/// The project the run's manifest names.
fn project(ws: &Workspace, id: &str) -> Option<String> {
    let run_dir = crate::workspace::seat::find_run_dir(&ws.root, id)?;
    let manifest = json(&ws.root.join(run_dir).join("manifest.json"))?;
    let project = manifest.get("project")?.as_str()?;
    (!project.is_empty()).then(|| project.to_owned())
}

/// The projects of the assets whose locator is the repository `origin`.
/// Read from the files: a pointer is read where there is no index.
fn projects(root: &Path, origin: &str) -> Vec<String> {
    let Ok(assets) = std::fs::read_dir(root.join("inventory").join("assets")) else {
        return Vec::new();
    };
    let mut found: Vec<String> = assets
        .flatten()
        .map(|entry| entry.path())
        .filter(|file| file.extension().is_some_and(|ext| ext == "json"))
        .filter_map(|file| json(&file))
        .filter(|asset| {
            let at = asset.get("locator").and_then(Value::as_str);
            at.and_then(crate::declared::last_two).as_deref() == Some(origin)
        })
        .filter_map(|asset| asset.get("projects").and_then(Value::as_array).cloned())
        .flatten()
        .filter_map(|one| one.as_str().map(str::to_owned))
        .collect();
    found.sort();
    found
}
