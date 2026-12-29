//! One listing and one read of each event and referenced snapshot, shared
//! by the live graph and historical loop comparison.
use super::replay::{History, blocked};
use super::{Graph, Snapshot, Snapshots, Splice};
use crate::plan::{event, inventory, pin};
use std::fs;
use std::path::{Component, Path};

type Files = Vec<(String, String)>;

/// Missing is empty. A partial listing or an unreadable entry could hide
/// the only revision, so even a readable /1 prefix cannot be used then.
fn files_in(root: &Path, dir: &str, include: fn(&str) -> bool) -> Result<Files, String> {
    let mut path = root.to_path_buf();
    let unlisted = |why: &str| format!("{dir}: {}", crate::gate::discover::unlisted_evidence(why));
    for part in Path::new(dir).components() {
        let Component::Normal(name) = part else {
            return Err(unlisted("not a KB-relative path"));
        };
        path.push(name);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Ok(m) if m.is_dir() => {}
            Ok(_) => return Err(unlisted("not a regular directory")),
            Err(e) => return Err(unlisted(&e.to_string())),
        }
    }
    let fault = |e: std::io::Error| unlisted(&e.to_string());
    let mut files = Vec::new();
    for entry in fs::read_dir(&path).map_err(fault)? {
        let entry = entry.map_err(fault)?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|name| format!("non-UTF-8 name {name:?} in {dir}"))?;
        if !include(&name) {
            continue;
        }
        if !entry.file_type().map_err(fault)?.is_file() {
            return Err(format!("{dir}/{name} is not a regular file"));
        }
        let text = crate::files::text(entry.path())
            .map_err(|e| format!("cannot read {dir}/{name} ({e})"))?;
        files.push((name, text));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

fn event_file(name: &str) -> bool {
    name.ends_with(".json")
        || ["revise-", "splice-", "done-", "skip-"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

pub(in crate::plan) enum Read<'a> {
    Live,
    Under(&'a [String]),
    Comparison,
}

/// Not an earlier-format reader (#573): the lenient reader, used when the
/// strict inventory does not read, still shows a plan when a pin is malformed or two
/// clones used the same sequence. A comparison needs unambiguous locks.
/// Neither case can supply a revision parent. Never relax file safety.
fn lenient_locks(
    root: &Path,
    run_dir: &str,
    run: &str,
    comparison: bool,
) -> Result<Option<Vec<String>>, String> {
    let dir = format!("{run_dir}/{}", pin::DIR);
    let files = files_in(root, &dir, |n| {
        n.starts_with("pin-") && n.ends_with(".json")
    })?;
    let mut pins = Vec::new();
    for (name, text) in files {
        if comparison && crate::catalog::source::duplicate_key(&text).is_some() {
            return Ok(None);
        }
        match pin::parse(&text, run, &format!("{dir}/{name}")) {
            Ok(p) if p.required.is_some() => pins.push(p),
            Err(_) if comparison => return Ok(None),
            _ => {}
        }
    }
    pins.sort_by_key(|p| p.seq);
    let Some((latest, required)) = pin::required_in_force(&pins) else {
        return Ok(Some(Vec::new()));
    };
    if comparison && pins.iter().filter(|p| p.seq == latest.seq).count() != 1 {
        return Ok(None);
    }
    Ok(Some(required.unskippable.clone()))
}

/// A comparison also captures raw `until` objects from the validated
/// splice events. A bad snapshot does not erase the event's locator.
pub(in crate::plan) fn recorded(
    root: &Path,
    run_dir: &str,
    run: &str,
    mode: Read<'_>,
    observe: &mut dyn FnMut(&str, &str, &Splice),
) -> (Graph, Snapshots) {
    let dir = format!("{run_dir}/{}", event::DIR);
    let files = match files_in(root, &dir, event_file) {
        Ok(files) => files,
        Err(why) => return (blocked(&dir, why), Snapshots::default()),
    };
    let templates = root.join(&dir).join(event::TEMPLATES);
    let snapshot = |digest: &str| {
        let hex = digest.strip_prefix("sha256:")?;
        let path = templates.join(format!("{hex}.toml"));
        if !templates.symlink_metadata().ok()?.is_dir() || !path.symlink_metadata().ok()?.is_file()
        {
            return None;
        }
        crate::files::bytes(path).ok()
    };
    let mut snapshots = Snapshots::default();
    let history = History::parse(run, &dir, files, &snapshot, &mut snapshots, observe);
    let locked = match mode {
        Read::Under(locks) => Some(locks),
        _ => None,
    };
    let skip_policy = crate::plan::required::find(root, None)
        .map(|r| r.author_policy())
        .unwrap_or_else(|_| crate::author::default_policy());
    let (graph, pins) = match inventory::read(root, run_dir, run) {
        Ok(policy) => {
            let res = history.resolve(run, &snapshots, Some(&policy), locked, &skip_policy);
            (res, policy.pins)
        }
        Err(why) if history.revised() => (Err(why), Vec::new()),
        Err(_) => {
            let res = lenient_locks(root, run_dir, run, matches!(mode, Read::Comparison)).and_then(
                |lenient| {
                    let mut graph = history.resolve(
                        run,
                        &snapshots,
                        None,
                        locked.or(lenient.as_deref()),
                        &skip_policy,
                    )?;
                    if lenient.is_none() {
                        graph
                            .invalid
                            .push((format!("{run_dir}/{}", pin::DIR), "policy-invalid".into()));
                    }
                    Ok(graph)
                },
            );
            (res, pin::read(root, run_dir, run).0)
        }
    };
    let mut graph = graph.unwrap_or_else(|why| blocked(&dir, why));
    if graph.obstruction.is_none() {
        graph.part = pin::part(root, run_dir, &pins);
    }
    (graph, snapshots)
}

/// Read and fold under the recorded policy at each revision and at the tip.
pub fn read(root: &Path, run_dir: &str, run: &str) -> Graph {
    recorded(root, run_dir, run, Read::Live, &mut |_, _, _| {}).0
}

/// `plan repin` asks what an alternate final lock list would lock. It
/// cannot change the policy at which an earlier revision was admitted.
pub fn read_under(root: &Path, run_dir: &str, run: &str, locked: &[String]) -> Graph {
    recorded(root, run_dir, run, Read::Under(locked), &mut |_, _, _| {}).0
}

/// Fold ordinary event files `(name, text)` filed under `dir` (KB-relative).
/// `snapshot` returns a template snapshot's bytes by digest.
pub fn fold(run: &str, dir: &str, files: Files, snapshot: Snapshot<'_>) -> Graph {
    fold_locked(run, dir, files, snapshot, &[])
}

/// A bare lock list without the pin inventory cannot justify a revision.
pub fn fold_locked(
    run: &str,
    dir: &str,
    files: Files,
    snapshot: Snapshot<'_>,
    locked: &[String],
) -> Graph {
    let mut snapshots = Snapshots::default();
    let history = History::parse(run, dir, files, snapshot, &mut snapshots, &mut |_, _, _| {});
    let allow_all = crate::author::policy::build(
        None,
        Some(&["operator".into(), "model".into(), "unwitnessed".into()]),
        None,
        None,
        None,
    );
    history
        .resolve(run, &snapshots, None, Some(locked), &allow_all)
        .unwrap_or_else(|why| blocked(dir, why))
}
