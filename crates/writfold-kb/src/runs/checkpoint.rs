//! `checkpoint`: plan an entry appended to a run's `checkpoint.md`, or a new
//! run (`--new-run`) whose first entry is the note.
use crate::error::{KbError, Result};
use crate::index::query;
use crate::runs::{self, SIDECAR};
use crate::session::Session;
use crate::time;
use crate::write::json::{Json, object};
use crate::write::run::{Checkpoint, MODES, NewRun, entry_file, observe_place, target};
use crate::write::{Op, Plan, artifact, one_line};
use sha2::{Digest, Sha256};
use std::path::Path;

/// The relative filename (`checkpoints/<UTC>-<6 hex>.md`, or
/// `checkpoints/<UTC>.<NNNN>-<6 hex>.md` when another entry at the same
/// second already exists so same-second writes stay strictly ordered) and
/// bytes of one create-only checkpoint entry (#1774).
fn checkpoint_entry_file(
    root: &Path,
    run_dir: Option<&str>,
    stamp: &str,
    note: &str,
) -> (String, Vec<u8>) {
    let bytes = entry_file(stamp, note).into_bytes();
    let compact: String = stamp.chars().filter(|c| *c != '-' && *c != ':').collect();
    let hex = &crate::hex::hex(&Sha256::digest(&bytes))[..6];
    let existing = run_dir.map_or(0, |dir| {
        runs::checkpoint_files(root, dir)
            .into_iter()
            .filter_map(|p| p.rsplit('/').next().map(str::to_owned))
            .filter(|name| {
                name.starts_with(&format!("{compact}-")) || name.starts_with(&format!("{compact}."))
            })
            .count()
    });
    let name = if existing == 0 {
        format!("checkpoints/{compact}-{hex}.md")
    } else {
        format!("checkpoints/{compact}.{existing:04}-{hex}.md")
    };
    (name, bytes)
}

pub fn plan(session: &Session<'_>, request: &Checkpoint, cwd: &Path) -> Result<Plan> {
    plan_with_worktree(session, request, cwd).map(|(plan, _)| plan)
}

/// Like [`plan`], also returning the local work-tree binding for a newly
/// created run (`<git dir>/writfold/worktrees/<id>`, #1783) so no absolute
/// machine path is written into tracked `writfold-run.json`.
pub(crate) fn plan_with_worktree(
    session: &Session<'_>,
    request: &Checkpoint,
    cwd: &Path,
) -> Result<(Plan, Option<String>)> {
    let note = request.note.trim();
    if note.is_empty() {
        return Err(KbError::Usage("checkpoint needs a non-empty --note".into()));
    }
    let stamp = time::stamp(session.now);
    if let Some(new) = &request.new_run {
        return keyed(session, request, new, (note, &stamp), cwd);
    }
    // A run another project's session made current is not written into from
    // a repository known to be another's (#1582).
    if request.run.is_none()
        && let Some(refusal) = crate::declared::applies::another_project(session.ws)
    {
        return Err(KbError::Refused(refusal));
    }
    let rec = target(session, request.run.as_deref())?;
    if runs::state(session, &rec) == "closed" {
        return Err(KbError::Refused(format!(
            "run {} is closed; reopen it with status {} --set open",
            rec.id, rec.id
        )));
    }
    // A checkpoint makes this run current. Check the local encoding before
    // publishing the tracked entry or its artifacts.
    crate::workspace::seat::pointer_line(&rec.id)?;
    let entries = runs::entries(session, &rec);
    if let Some(last) = entries.last() {
        let body = session
            .lines(&last.path, last.section.first + 1, last.section.last)
            .join("\n");
        if body.trim() == note {
            return Err(KbError::Refused(format!(
                "the last entry of {} ({}) already holds this note",
                last.path, last.section.name
            )));
        }
    }
    let run_dir = runs::dir(&rec);
    let (entry_rel, entry_bytes) =
        checkpoint_entry_file(&session.ws.root, Some(&run_dir), &stamp, note);
    let op = Op::Create {
        path: format!("{run_dir}/{entry_rel}"),
        bytes: entry_bytes,
    };
    let mut ops = Vec::new();
    let mut notes = Vec::new();
    if let Some((name, bytes)) = artifact::file(session, &rec.id, &stamp, &request.artifacts)? {
        let path = format!("{run_dir}/{name}");
        notes.push(format!(
            "{} artifact(s) recorded in {path}",
            request.artifacts.len()
        ));
        ops.push(Op::Create { path, bytes });
    }
    ops.push(op);
    Ok((
        Plan {
            ops,
            show: Some(rec.id.clone()),
            notes,
            current: Some(rec.id.clone()),
            verb: "checkpoint",
            args: vec![rec.id, stamp],
        },
        None,
    ))
}

/// `--new-run`, with or without `--key`: create, continue or refuse, as
/// the proved `runs::keyed` decides over the open runs that carry the key.
fn keyed(
    session: &Session<'_>,
    request: &Checkpoint,
    new: &NewRun,
    (note, stamp): (&str, &str),
    cwd: &Path,
) -> Result<(Plan, Option<String>)> {
    let Some(key) = new.key.as_deref() else {
        let (mut plan, wt) = new_run(session, new, (note, &request.artifacts), stamp, cwd)?;
        plan.notes.extend(same_task(session, new)?);
        return Ok((plan, wt));
    };
    let key = runs::key::valid(key).map_err(KbError::Usage)?;
    let found = runs::key::carrying(&session.ws.root, key);
    let open = runs::key::open(&found);
    match writfold_core::runs::keyed(open.len()) {
        writfold_core::runs::Keyed::Ambiguous => Err(KbError::Refused(format!(
            "!duplicate-key: runs {} are all open for key {key}; close all but one (writfold kb status RUN --set closed)",
            open.join(" and ")
        ))),
        writfold_core::runs::Keyed::Existing => {
            let id = open.first().cloned().unwrap_or_default();
            if found.iter().any(|(r, s)| r == &id && s == "closed-unseen") {
                return Err(KbError::Refused(format!(
                    "run {id} carries key {key} and is closed with unseen records (!unseen); close it over them (writfold kb status {id} --set closed) or reopen it (writfold kb status {id} --set open --note TEXT)"
                )));
            }
            continued(session, request, &id, key).map(|plan| (plan, None))
        }
        writfold_core::runs::Keyed::New => {
            let (mut plan, wt) = new_run(session, new, (note, &request.artifacts), stamp, cwd)?;
            plan.ops.insert(0, crate::runs::key::free(key));
            for (id, state) in &found {
                plan.notes.push(format!(
                    "run {id} carries this key and is {state}; it does not count"
                ));
            }
            Ok((plan, wt))
        }
    }
}

/// One open run carries the key: no run is created; it becomes current
/// and the note is appended unless its last entry already holds it.
fn continued(session: &Session<'_>, request: &Checkpoint, id: &str, key: &str) -> Result<Plan> {
    let again = Checkpoint {
        run: Some(id.to_owned()),
        new_run: None,
        note: request.note.clone(),
        artifacts: request.artifacts.clone(),
    };
    let already = format!("run {id} is already open for key {key}; no run was created");
    match plan(session, &again, Path::new(".")) {
        Ok(mut found) => {
            found.notes.insert(0, already);
            Ok(found)
        }
        Err(KbError::Refused(why)) if why.contains("already holds this note") => Ok(Plan {
            ops: Vec::new(),
            show: Some(id.to_owned()),
            notes: vec![already, "its last entry already holds this note".into()],
            current: Some(id.to_owned()),
            verb: "checkpoint",
            args: vec![id.to_owned()],
        }),
        Err(other) => Err(other),
    }
}

/// Without `--key`: a note naming an open run with the same project and
/// task text, so a second run for one piece of work is visible.
fn same_task(session: &Session<'_>, new: &NewRun) -> Result<Vec<String>> {
    let mut notes = Vec::new();
    for rec in query::records(&session.conn, "kind = 'run' ORDER BY id", &[])? {
        let manifest = session.text(&rec.path).unwrap_or_default();
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&manifest) else {
            continue;
        };
        let same = value.get("project").and_then(|v| v.as_str()) == Some(new.project.trim())
            && value.get("task").and_then(|v| v.as_str()) == Some(new.task.trim());
        if same && runs::state(session, &rec) == "open" {
            let (id, next) = match crate::emit::attach_command(&rec.id) {
                Some(command) => (rec.id, format!("; to continue it: {command}")),
                None => (format!("{:?}", rec.id), String::new()),
            };
            notes.push(format!(
                "run {id} is open with the same project and task{next}"
            ));
        }
    }
    Ok(notes)
}

fn new_run(
    session: &Session<'_>,
    new: &NewRun,
    (note, artifacts): (&str, &[String]),
    stamp: &str,
    cwd: &Path,
) -> Result<(Plan, Option<String>)> {
    let project = one_line("--project", &new.project)?;
    let task = one_line("--task", &new.task)?;
    let mode = new.mode.clone().unwrap_or_else(|| "authoring".into());
    if !MODES.contains(&mode.as_str()) {
        return Err(KbError::Usage(format!(
            "--mode must be one of {}",
            MODES.join(", ")
        )));
    }
    let compact: String = stamp.chars().filter(|c| *c != '-' && *c != ':').collect();
    let mut salt = Sha256::new();
    salt.update(format!("{stamp}\0{}\0{project}\0{task}", std::process::id()).as_bytes());
    salt.update(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
            .to_le_bytes(),
    );
    let id = format!("run-{compact}-{}", &crate::hex::hex(&salt.finalize())[..6]);
    let manifest = object(&[
        ("schema_version", Json::Int(1)),
        ("run_id", Json::Text(id.clone())),
        ("task", Json::Text(task.clone())),
        ("project", Json::Text(project.clone())),
        ("mode", Json::Text(mode.clone())),
        ("created", Json::Text(stamp.to_owned())),
        ("state", Json::Text("open".into())),
    ]);
    let mut extra = vec![
        ("schema", Json::Text("writfold-run/1".into())),
        ("run_id", Json::Text(id.clone())),
        ("state", Json::Text("open".into())),
    ];
    if let Some(key) = &new.key {
        extra.push(("key", Json::Text(key.clone())));
    }
    let (tracked_place, local_worktree) = place(session, cwd)?;
    extra.extend(tracked_place);
    let mut notes = Vec::new();
    if query::record(&session.conn, &format!("project:{project}"))?.is_none() {
        notes.push(format!("no project {project} in the KB yet"));
    }
    let run_dir = crate::layout::new_run_dir(&id)
        .ok_or_else(|| KbError::Refused(format!("run ID {id} has no readable date")))?;
    let (first_name, first_bytes) = checkpoint_entry_file(&session.ws.root, None, stamp, note);
    let mut files = vec![
        ("manifest.json".to_owned(), manifest.into_bytes()),
        (first_name, first_bytes),
        (SIDECAR.to_owned(), object(&extra).into_bytes()),
        ("observations/".to_owned(), Vec::new()),
        ("receipts/".to_owned(), Vec::new()),
    ];
    if let Some(file) = artifact::file(session, &id, stamp, artifacts)? {
        notes.push(format!(
            "{} artifact(s) recorded in {run_dir}/{}",
            artifacts.len(),
            file.0
        ));
        files.push(file);
    }
    Ok((
        Plan {
            ops: vec![Op::CreateDir {
                path: run_dir,
                files,
            }],
            show: Some(id.clone()),
            notes,
            current: Some(id.clone()),
            verb: "checkpoint",
            args: vec![id, stamp.to_owned(), project, task, mode],
        },
        local_worktree,
    ))
}

type PlaceFields = (Vec<(&'static str, Json)>, Option<String>);

fn place(session: &Session<'_>, cwd: &Path) -> Result<PlaceFields> {
    let Some(git) = &session.git else {
        return Ok((Vec::new(), None));
    };
    let mut tracked = Vec::new();
    let mut worktree = None;
    for (k, v) in observe_place(git, cwd)?
        .map(|p| p.fields)
        .unwrap_or_default()
    {
        if k == "worktree" {
            worktree = Some(v);
        } else {
            tracked.push((k, Json::Text(v)));
        }
    }
    Ok((tracked, worktree))
}
