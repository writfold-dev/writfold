//! `checkpoint`: append one entry to a run's `checkpoint.md`, or start a
//! run (`--new-run`) whose first entry is the note.
//!
//! An entry is a blank line, `## <UTC time>`, a blank line and the note.
//! A new run is one directory staged and renamed into place: the manifest
//! in the prototype's shape (it rejects unknown keys and knows only the
//! state `open`), the checkpoint, the sidecar with the working repository,
//! branch, worktree and base commit (recorded, never created), and empty
//! `observations/` and `receipts/` directories.
use super::json::{Json, object};
use super::{Op, Plan, artifact, atomic::digest, one_line};
use crate::error::{KbError, Result};
use crate::index::IndexState;
use crate::index::query::{self, Rec};
use crate::layout::Kind;
use crate::runs::{self, SIDECAR};
use crate::session::Session;
use crate::time;
use crate::workspace::{CANCELLED, budgets, find_repo};
use sha2::{Digest, Sha256};
use std::path::Path;
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{GitExecutable, KbRepository, kb_status};

pub const MODES: [&str; 3] = ["advice", "authoring", "review"];

/// `--new-run --project P --task T [--mode M] [--key K]`.
#[derive(Clone, Debug)]
pub struct NewRun {
    pub project: String,
    pub task: String,
    pub mode: Option<String>,
    /// One open run per key (#244): continue the run that carries it.
    pub key: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Checkpoint {
    pub run: Option<String>,
    pub new_run: Option<NewRun>,
    pub note: String,
    /// `--artifact <store>@<rev>:<path>`, repeatable ([`super::artifact`]).
    pub artifacts: Vec<String>,
}

/// `checkpoint --from-draft SESSION [--run ID | --new-run …]`: the note is
/// the session's local draft, which is removed once the entry is written.
#[derive(Clone, Debug)]
pub struct FromDraft {
    pub session: String,
    pub run: Option<String>,
    pub new_run: Option<NewRun>,
    pub artifacts: Vec<String>,
}

/// The checkpoint a draft becomes: the run named, else the draft's run when
/// the KB still has it, else the current-run pointer.
pub fn from_draft(session: &Session<'_>, state: &Path, request: &FromDraft) -> Result<Checkpoint> {
    let draft = crate::draft::load(state, &request.session)?.ok_or_else(|| {
        KbError::Refused(format!(
            "no draft for session {} in this KB",
            request.session
        ))
    })?;
    let note = crate::draft::note(&request.session, &draft)?;
    let mut run = request.run.clone();
    if run.is_none()
        && request.new_run.is_none()
        && let Some(id) = crate::draft::text(&draft, "run")
        && query::record(&session.conn, &id)?.is_some_and(|r| r.kind == "run")
    {
        run = Some(id);
    }
    Ok(Checkpoint {
        run,
        new_run: request.new_run.clone(),
        note,
        artifacts: request.artifacts.clone(),
    })
}

/// The bytes of one entry.
pub fn entry(stamp: &str, note: &str) -> String {
    format!("\n## {stamp}\n\n{}\n", note.trim())
}

pub fn plan(session: &Session<'_>, request: &Checkpoint, cwd: &Path) -> Result<Plan> {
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
    let (path, entries) = runs::entries(session, &rec);
    let old = session.to_add_to(&path)?;
    if let Some(last) = entries.last() {
        let body = session.lines(&path, last.first + 1, last.last).join("\n");
        if body.trim() == note {
            return Err(KbError::Refused(format!(
                "the last entry of {path} ({}) already holds this note",
                last.name
            )));
        }
    }
    let addition = entry(&stamp, note);
    let op = match old {
        None => Op::Create {
            path: path.clone(),
            bytes: addition.into_bytes(),
        },
        Some(text) => Op::Replace {
            path: path.clone(),
            expected: digest(text.as_bytes()),
            bytes: format!("{text}{addition}").into_bytes(),
        },
    };
    let mut ops = Vec::new();
    let mut notes = Vec::new();
    if let Some((name, bytes)) = artifact::file(session, &rec.id, &stamp, &request.artifacts)? {
        let path = format!("{}/{name}", runs::dir(&rec));
        notes.push(format!(
            "{} artifact(s) recorded in {path}",
            request.artifacts.len()
        ));
        ops.push(Op::Create { path, bytes });
    }
    ops.push(op);
    Ok(Plan {
        ops,
        show: Some(rec.id.clone()),
        notes,
        current: Some(rec.id.clone()),
        verb: "checkpoint",
        args: vec![rec.id, stamp],
    })
}

/// The run named, else the current-run pointer.
pub(crate) fn target(session: &Session<'_>, named: Option<&str>) -> Result<Rec> {
    let id = match named {
        Some(id) => id.to_owned(),
        None => {
            let found = crate::workspace::seat::current(session.ws, &session.ws.seat);
            let (found, _) = found.ok_or_else(|| {
                KbError::Refused(
                    "no current run: pass --run ID, or start one with --new-run --project P --task T"
                        .into(),
                )
            })?;
            session.ws.trace().chose = Some((found.id.clone(), found.level));
            found.id
        }
    };
    match query::record(&session.conn, &id)? {
        Some(rec) if rec.kind == "run" => Ok(rec),
        _ => on_disk(session, &id),
    }
}

/// The run `id` from its own files, for an index that does not hold it yet
/// (#1772). "No run" is said only when its folder is not there.
fn on_disk(session: &Session<'_>, id: &str) -> Result<Rec> {
    let no_run = || KbError::Refused(format!("no run {id} in the KB"));
    if id.contains(['/', '\\']) || matches!(id, "" | "." | "..") {
        return Err(no_run());
    }
    let cannot = |why: String| {
        KbError::Refused(format!(
            "cannot tell whether run {id} can be written to: {why}; next: try again, or writfold kb lint --records"
        ))
    };
    let dir = session.ws.root.join("runs").join(id);
    match std::fs::symlink_metadata(&dir) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Err(no_run()),
        Err(why) => return Err(cannot(why.to_string())),
        Ok(_) => {}
    }
    if !matches!(session.index, IndexState::Behind(_)) {
        return Err(cannot(
            "the index does not take its folder for a run".into(),
        ));
    }
    let path = format!("runs/{id}/manifest.json");
    let bytes =
        crate::files::bytes(session.ws.root.join(&path)).map_err(|why| cannot(why.to_string()))?;
    let facts = crate::parse::parse(&path, Kind::Run, &bytes).map_err(&cannot)?;
    let record = facts.record.filter(|record| record.id == id);
    let record = record.ok_or_else(|| cannot(format!("{path} does not name it")))?;
    Ok(Rec {
        id: record.id,
        kind: "run".into(),
        path,
        line: record.line,
        title: record.title,
        status: record.status,
        project: record.project,
        created: record.created,
        updated: record.updated,
        summary: record.summary,
        extra: record.extra,
    })
}

/// `--new-run`, with or without `--key`: create, continue or refuse, as
/// the proved `runs::keyed` decides over the open runs that carry the key.
fn keyed(
    session: &Session<'_>,
    request: &Checkpoint,
    new: &NewRun,
    (note, stamp): (&str, &str),
    cwd: &Path,
) -> Result<Plan> {
    let Some(key) = new.key.as_deref() else {
        let mut plan = new_run(session, new, (note, &request.artifacts), stamp, cwd)?;
        plan.notes.extend(same_task(session, new)?);
        return Ok(plan);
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
            continued(session, request, &id, key)
        }
        writfold_core::runs::Keyed::New => {
            let mut plan = new_run(session, new, (note, &request.artifacts), stamp, cwd)?;
            plan.ops.insert(0, crate::runs::key::free(key));
            for (id, state) in &found {
                plan.notes.push(format!(
                    "run {id} carries this key and is {state}; it does not count"
                ));
            }
            Ok(plan)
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
) -> Result<Plan> {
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
    extra.extend(place(session, cwd)?);
    let mut notes = Vec::new();
    if query::record(&session.conn, &format!("project:{project}"))?.is_none() {
        notes.push(format!("no project {project} in the KB yet"));
    }
    let mut files = vec![
        ("manifest.json".to_owned(), manifest.into_bytes()),
        ("checkpoint.md".to_owned(), entry(stamp, note).into_bytes()),
        (SIDECAR.to_owned(), object(&extra).into_bytes()),
        ("observations/".to_owned(), Vec::new()),
        ("receipts/".to_owned(), Vec::new()),
    ];
    if let Some(file) = artifact::file(session, &id, stamp, artifacts)? {
        notes.push(format!(
            "{} artifact(s) recorded in runs/{id}/{}",
            artifacts.len(),
            file.0
        ));
        files.push(file);
    }
    Ok(Plan {
        ops: vec![Op::CreateDir {
            path: format!("runs/{id}"),
            files,
        }],
        show: Some(id.clone()),
        notes,
        current: Some(id.clone()),
        verb: "checkpoint",
        args: vec![id, stamp.to_owned(), project, task, mode],
    })
}

/// Where the work happens: the repository enclosing `cwd`, its branch,
/// worktree and HEAD, and how many paths are dirty there. Recorded only;
/// nothing is created.
pub struct Place {
    pub fields: Vec<(&'static str, String)>,
    pub dirty: usize,
}

fn place(session: &Session<'_>, cwd: &Path) -> Result<Vec<(&'static str, Json)>> {
    let Some(git) = &session.git else {
        return Ok(Vec::new());
    };
    Ok(observe_place(git, cwd)?
        .map(|p| p.fields)
        .unwrap_or_default()
        .into_iter()
        .map(|(k, v)| (k, Json::Text(v)))
        .collect())
}

/// The [`Place`] of `cwd`, or `None` outside a repository.
pub fn observe_place(git: &GitExecutable<'_>, cwd: &Path) -> Result<Option<Place>> {
    let Ok(Some(repo)) = find_repo(cwd) else {
        return Ok(None);
    };
    let reads = KbRepository {
        git_dir: &repo.git_dir,
        work_tree: Some(&repo.work_tree),
        programs: Programs::Checked,
    };
    let status = kb_status(git, reads, ".", budgets()?, &CANCELLED)?;
    let name = crate::declared::remote_name(&repo.git_dir)
        .or_else(|| {
            repo.work_tree
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    let mut fields = vec![("repo", name)];
    if let Some(branch) = status.branch {
        fields.push(("branch", branch));
    }
    fields.push(("worktree", repo.work_tree.to_string_lossy().into_owned()));
    if let Some(head) = status.head {
        fields.push(("base", head.as_str().to_owned()));
    }
    Ok(Some(Place {
        fields,
        dirty: status.dirty.len(),
    }))
}
