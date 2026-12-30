//! Request types and pure run-resolution helpers for `checkpoint`; planning
//! lives in [`crate::runs::checkpoint`].
use crate::error::{KbError, Result};
use crate::index::IndexState;
use crate::index::query::{self, Rec};
use crate::layout::Kind;
use crate::session::Session;
use crate::workspace::{CANCELLED, budgets, find_repo};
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

/// The bytes of one standalone checkpoint entry file (#1774).
pub fn entry_file(stamp: &str, note: &str) -> String {
    format!("## {stamp}\n\n{}\n", note.trim())
}

/// The run named, else the current-run pointer (refusing another project's
/// shared pointer in a known repository, #1612).
pub(crate) fn target(session: &Session<'_>, named: Option<&str>) -> Result<Rec> {
    let id = match named {
        Some(id) => id.to_owned(),
        None => {
            let found = crate::declared::applies::current_known(session.ws, &session.ws.seat);
            let (found, _) = found.ok_or_else(|| {
                let msg =
                    crate::declared::applies::another_project_at(session.ws, &session.ws.seat)
                        .unwrap_or_else(|| {
                            "no current run: pass --run ID, or start one with --new-run --project P --task T"
                                .into()
                        });
                KbError::Refused(msg)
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
    let Some(rel_dir) = crate::workspace::seat::find_run_dir(&session.ws.root, id) else {
        return Err(no_run());
    };
    if !matches!(session.index, IndexState::Behind(_)) {
        return Err(cannot(
            "the index does not take its folder for a run".into(),
        ));
    }
    let path = format!("{rel_dir}/manifest.json");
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

/// Where the work happens: the repository enclosing `cwd`, its branch,
/// worktree and HEAD, and how many paths are dirty there. Recorded only;
/// nothing is created.
pub struct Place {
    pub fields: Vec<(&'static str, String)>,
    pub dirty: usize,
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
