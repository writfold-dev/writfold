//! `kb handoff receive`: pin the actual update, run the approved commands
//! and judge exactly that fresh run. Git, not this call, updates the ref.
mod checkout;
use super::{origins, policy};
use crate::Request;
use crate::emit::{Frame, Output};
use crate::error::{KbError, Result};
use crate::gate;
use crate::session::Session;
use crate::workspace::{CANCELLED, GitTool, Workspace, budgets, find_repo};
use crate::write::{
    atomic,
    run::{self, Checkpoint, NewRun},
};
use checkout::{Checkout, Scratch};
use std::fs;
use std::path::{Path, PathBuf};
use writfold_domain::GitObjectId;
use writfold_runtime::git::{GitExecutable, receive_tip};

#[derive(Clone, Debug)]
pub struct Receive {
    pub protected: String,
    pub old: String,
    pub candidate: String,
    /// The base the receiver measures from, its own word (#507).
    pub base: Option<String>,
    pub repo: Option<PathBuf>,
    pub project: Option<String>,
    /// The receiving Git's quarantine directory, if any.
    pub objects: Option<PathBuf>,
}

fn project(r: &Receive, dir: &Path) -> Result<String> {
    let base = dir.file_name().and_then(|s| s.to_str()).unwrap_or("repo");
    let name = r
        .project
        .as_deref()
        .unwrap_or_else(|| base.strip_suffix(".git").unwrap_or(base));
    if matches!(name, "" | "." | ".." | ".git")
        || name.contains(['/', '\\'])
        || name.trim() != name
        || name.chars().any(char::is_control)
    {
        return Err(KbError::Refused(
            "--project must be a single directory name".into(),
        ));
    }
    Ok(name.to_owned())
}

fn repository(dir: &Path) -> Result<(PathBuf, PathBuf)> {
    let git_dir = if !dir.join(".git").try_exists()?
        && dir.join("objects").is_dir()
        && dir.join("HEAD").is_file()
    {
        dir.to_owned()
    } else {
        find_repo(dir)?
            .filter(|r| r.work_tree == dir)
            .ok_or_else(|| {
                KbError::Refused(format!("--repo {} is not a repository root", dir.display()))
            })?
            .git_dir
    };
    let common = match fs::read_to_string(git_dir.join("commondir")) {
        Ok(path) => git_dir.join(path.trim_end()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => git_dir.clone(),
        Err(e) => return Err(e.into()),
    };
    Ok((git_dir, fs::canonicalize(common.join("objects"))?))
}

fn oid(value: &str, flag: &str) -> Result<GitObjectId> {
    value
        .parse()
        .map_err(|e| KbError::Refused(format!("{flag} must be a full commit OID ({e:?})")))
}

fn pins(
    git: &GitExecutable<'_>,
    r: &Receive,
    git_dir: &Path,
) -> Result<(GitObjectId, GitObjectId)> {
    let old = oid(&r.old, "--old")?;
    let new = oid(&r.candidate, "--candidate")?;
    if old.as_str().bytes().all(|b| b == b'0') {
        return Err(KbError::Refused(format!(
            "{} cannot be created: no approved policy yet",
            r.protected
        )));
    }
    if new.as_str().bytes().all(|b| b == b'0') {
        return Err(KbError::Refused(format!(
            "{} cannot be deleted",
            r.protected
        )));
    }
    let tip =
        receive_tip(git, git_dir, &r.protected, budgets()?, &CANCELLED)?.ok_or_else(|| {
            KbError::Refused(format!(
                "--protected {} must be an existing full ref directly naming a commit",
                r.protected
            ))
        })?;
    if tip != old {
        return Err(KbError::Refused(format!(
            "{} points to {tip}, not --old {old}",
            r.protected
        )));
    }
    if new.format() != tip.format() {
        return Err(KbError::Refused(
            "--candidate must use the protected ref's object format".into(),
        ));
    }
    if tip == new {
        return Err(KbError::Refused(origins::shared_policy()));
    }
    Ok((tip, new))
}

/// Use the checkpoint planner and its explicit new ID, never the seat's
/// current run or a row parsed back out of a paged answer.
fn open_run(
    session: &Session<'_>,
    request: &Request,
    checkout: &Checkout,
    protected: &str,
) -> Result<String> {
    let ws = session.ws;
    let repo = ws
        .repo
        .as_ref()
        .ok_or_else(|| KbError::Refused("receive needs a private KB under Git".into()))?;
    let state = repo.git_dir.join("writfold");
    let checkpoint = Checkpoint {
        run: None,
        new_run: Some(NewRun {
            project: checkout.subject.name.clone(),
            task: format!("receive {}", checkout.candidate),
            mode: None,
            key: None,
        }),
        note: format!(
            "handoff receive: {protected} = {}, candidate {}",
            checkout.policy, checkout.candidate
        ),
        artifacts: Vec::new(),
    };
    let plan = run::plan(session, &checkpoint, &checkout.subject.top)?;
    let id = plan
        .current
        .ok_or_else(|| std::io::Error::other("checkpoint planner returned no run"))?;
    atomic::apply(&ws.root, &state, &plan.ops, request.probe)?;
    crate::seat::make_current(&state, &ws.seat, &id)?;
    Ok(id)
}

/// A file error says the step it came from: its own words name no file, so
/// without this a failure that shows once in a while cannot be found (#1305).
fn step<T, E: Into<KbError>>(what: &str, done: std::result::Result<T, E>) -> Result<T> {
    done.map_err(|why| match why.into() {
        KbError::Io(why) => KbError::Io(std::io::Error::new(why.kind(), format!("{what}: {why}"))),
        other => other,
    })
}

pub(crate) fn execute(ws: &Workspace, request: &Request, r: &Receive, now: i64) -> Result<Output> {
    let dir = fs::canonicalize(
        request
            .cwd
            .join(r.repo.as_deref().unwrap_or(Path::new("."))),
    )?;
    let project = project(r, &dir)?;
    let (git_dir, objects) = repository(&dir)?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let (tip, candidate) = pins(&git, r, &git_dir)?;
    let mut stores = vec![objects];
    if let Some(extra) = &r.objects {
        stores.push(fs::canonicalize(request.cwd.join(extra))?);
    }
    let mut scratch = step("making the scratch directory", Scratch::create())?;
    let prepared = Checkout::prepare(&git, &scratch, project, stores, tip, candidate);
    let checkout = step("preparing the scratch checkout", prepared)?;
    let subject = &checkout.subject;
    let required = policy::read(&git, subject, &checkout.policy)?;
    checkout.validate(&required)?;
    let receiver = super::receiver_base(&git, subject, r.base.as_deref(), &checkout.candidate)?;
    let snapshot = gate::subject::at_commit(&git, subject, checkout.candidate.clone())?;
    let run = {
        let session = Session::open(ws, Some(&tool), false, now)?;
        for d in required.definitions.iter().flatten() {
            gate::premises::capture(&session, d)?;
        }
        let opened = open_run(&session, request, &checkout, &r.protected);
        step("opening the run", opened)?
    };
    for (n, entry) in required.definitions.iter().enumerate() {
        let definition = entry
            .as_ref()
            .map_err(|why| KbError::Refused(why.clone()))?;
        if n != 0 {
            let reset = checkout.reset(&git, &mut scratch);
            step("resetting the scratch checkout", reset)?;
        }
        let session = Session::open(ws, Some(&tool), false, now)?;
        // The receiver's own base is handed to the gates that declare one.
        let asked = r.base.as_deref().filter(|_| definition.base.is_some());
        let at = (definition, asked);
        let ran = gate::bound(&session, &tool, request, &run, subject, at, || {
            checkout.drift(definition)
        });
        step(&format!("running gate {}", definition.id), ran)?;
    }
    let session = Session::open(ws, Some(&tool), false, now)?;
    let rec = gate::target(&session, Some(&run))?;
    let answer = super::judge(
        &session,
        &rec,
        subject,
        snapshot,
        (&checkout.policy, &r.protected),
        required,
        (origins::Call::Receive, receiver.as_ref()),
    );
    // Closed only now: a base is resolved again against the candidate's
    // objects while the receipts are judged (#507).
    step("removing the scratch directory", scratch.close())?;
    let frame = Frame {
        verb: "handoff".into(),
        args: vec![
            "receive".into(),
            r.protected.clone(),
            r.old.clone(),
            r.candidate.clone(),
            run,
        ],
        budget: request.budget,
        cursor: None,
        json: request.json,
    };
    session.emit(&answer, &frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_error_names_its_step_and_keeps_its_exit_code() {
        let gone = std::io::Error::from(std::io::ErrorKind::NotFound);
        let said = step::<(), _>("preparing the scratch checkout", Err(gone)).err();
        let said = said.map(|why| (why.exit_code(), why.to_string()));
        assert!(said.is_some_and(|(exit, why)| {
            exit == 1 && why.starts_with("filesystem: preparing the scratch checkout: ")
        }));
        let refused = KbError::Refused("no".into());
        let kept = step::<(), _>("opening the run", Err(refused)).err();
        assert!(kept.is_some_and(|why| why.to_string() == "refused: no"));
    }
}
