//! `kb handoff receive`: pin the actual update, run the approved commands
//! and judge exactly that fresh run. Git, not this call, updates the ref.
mod checkout;
use super::{origins, policy};
use crate::emit::Answers as _;
use crate::emit::{Frame, Output};
use crate::error::{KbError, Result};
use crate::gate;
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{CANCELLED, GitTool, Workspace, budgets, find_repo};
use crate::write::run::{Checkpoint, NewRun};
use checkout::{Checkout, Scratch};
use std::fs;
use std::io::ErrorKind;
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
        .unwrap_or_else(|| writfold_records::repo_url::without_git(base));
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
    let common = match crate::files::text(git_dir.join("commondir")) {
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
    probe: crate::write::Probe,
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
    let plan = crate::runs::checkpoint::plan(session, &checkpoint, &checkout.subject.top)?;
    let id = plan
        .current
        .ok_or_else(|| std::io::Error::other("checkpoint planner returned no run"))?;
    crate::write::apply(ws, &state, "handoff receive", &plan.ops, probe)?;
    crate::workspace::seat::make_current(&state, &ws.seat, &id)?;
    Ok(id)
}

/// Where `receive` is, for a file error: its own words name no file, so
/// without this a failure that shows once in a while cannot be found (#1305).
struct At {
    step: &'static str,
    gate: Option<String>,
}

impl At {
    fn to(&mut self, step: &'static str) {
        (self.step, self.gate) = (step, None);
    }

    /// `why` with the step, the gate's name in it once; an error that is not
    /// about a file says what it is about itself.
    fn told(&self, why: KbError) -> KbError {
        let (kind, said) = match why {
            KbError::Io(why) => (why.kind(), why.to_string()),
            KbError::Fs(why) => (ErrorKind::Other, why.to_string()),
            other => return other,
        };
        let step = match &self.gate {
            Some(id) if !said.starts_with(&format!("gate {id}")) => format!("running gate {id}"),
            Some(_) => "running a gate".to_owned(),
            None => self.step.to_owned(),
        };
        KbError::Io(std::io::Error::new(kind, format!("{step}: {said}")))
    }
}

/// What every gate of one `receive` is run with.
struct Receiving<'a> {
    ws: &'a Workspace,
    probe: crate::write::Probe,
    contain: &'a crate::gate::contain::Contain,
    base: Option<&'a str>,
    now: i64,
}

/// Run each required gate in a checkout of its own.
fn run_gates(
    on: &Receiving<'_>,
    (tool, git): (&GitTool, &GitExecutable<'_>),
    (checkout, scratch): (&Checkout, &mut Scratch),
    (required, run): (&policy::Required, &str),
    at: &mut At,
) -> Result<()> {
    for (n, entry) in required.definitions.iter().enumerate() {
        let definition = entry
            .as_ref()
            .map_err(|why| KbError::Refused(why.clone()))?;
        if n != 0 {
            at.to("resetting the scratch checkout");
            checkout.reset(git, scratch)?;
        }
        at.to("opening the KB");
        let session = Session::open(on.ws, Some(tool), false, on.now)?;
        // The receiver's own base is handed to the gates that declare one.
        let asked = on.base.filter(|_| definition.base.is_some());
        at.gate = Some(definition.id.clone());
        let wanted = (definition, asked);
        let subject = &checkout.subject;
        gate::bound(
            &session,
            tool,
            (on.probe, on.contain),
            (run, subject),
            wanted,
            || checkout.drift(definition),
        )?;
    }
    Ok(())
}

pub(crate) fn execute(
    ws: &Workspace,
    request: &Place,
    probe: crate::write::Probe,
    contain: &crate::gate::contain::Contain,
    r: &Receive,
    now: i64,
) -> Result<Output> {
    let mut at = At {
        step: "finding the repository",
        gate: None,
    };
    received(ws, request, probe, contain, r, (now, &mut at)).map_err(|why| at.told(why))
}

fn received(
    ws: &Workspace,
    request: &Place,
    probe: crate::write::Probe,
    contain: &crate::gate::contain::Contain,
    r: &Receive,
    (now, at): (i64, &mut At),
) -> Result<Output> {
    let repo = r.repo.as_deref().unwrap_or(Path::new("."));
    let dir = fs::canonicalize(request.cwd.join(repo))?;
    at.to("reading the project's name");
    let project = project(r, &dir)?;
    at.to("reading the repository");
    let (git_dir, objects) = repository(&dir)?;
    at.to("starting Git");
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    at.to("reading the pinned commits");
    let (tip, candidate) = pins(&git, r, &git_dir)?;
    let mut stores = vec![objects];
    if let Some(extra) = &r.objects {
        at.to("finding the other object store");
        stores.push(fs::canonicalize(request.cwd.join(extra))?);
    }
    at.to("making the scratch directory");
    let mut scratch = Scratch::create()?;
    at.to("preparing the scratch checkout");
    let checkout = Checkout::prepare(&git, &scratch, project, stores, tip, candidate)?;
    let subject = &checkout.subject;
    at.to("reading the required gates");
    let required = policy::read(&git, subject, &checkout.policy)?;
    checkout.validate(&required)?;
    at.to("reading the candidate");
    let receiver = super::receiver_base(&git, subject, r.base.as_deref(), &checkout.candidate)?;
    let snapshot = gate::subject::at_commit(&git, subject, checkout.candidate.clone())?;
    let run = {
        at.to("opening the KB");
        let session = Session::open(ws, Some(&tool), false, now)?;
        at.to("reading the gates' premises");
        for d in required.definitions.iter().flatten() {
            gate::premises::capture(&session, d)?;
        }
        at.to("opening the run");
        open_run(&session, probe, &checkout, &r.protected)?
    };
    let receiving = Receiving {
        ws,
        probe,
        contain,
        base: r.base.as_deref(),
        now,
    };
    let checked = (&checkout, &mut scratch);
    run_gates(&receiving, (&tool, &git), checked, (&required, &run), at)?;
    at.to("opening the KB");
    let session = Session::open(ws, Some(&tool), false, now)?;
    at.to("judging the receipts");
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
    at.to("removing the scratch directory");
    scratch.close()?;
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
    at.to("writing the answer");
    session.emit(&answer, &frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_error_names_its_step_and_keeps_its_exit_code() {
        let gone = || KbError::Io(std::io::Error::from(ErrorKind::NotFound));
        let mut at = At {
            step: "finding the repository",
            gate: None,
        };
        let said = at.told(gone());
        assert_eq!(said.exit_code(), 1);
        let first = said.to_string();
        assert!(first.starts_with("filesystem: finding the repository: "));
        at.to("writing the answer");
        let later = at.told(gone()).to_string();
        assert!(later.starts_with("filesystem: writing the answer: "));
        let refused = at.told(KbError::Refused("no".into()));
        assert_eq!(refused.to_string(), "refused: no");
    }

    #[test]
    fn a_gates_name_is_in_the_error_once() {
        let at = At {
            step: "",
            gate: Some("unit".into()),
        };
        for why in ["gate unit did not run: x", "gate unit: x", "disk gone"] {
            let said = at.told(std::io::Error::other(why).into()).to_string();
            assert_eq!(said.matches("gate unit").count(), 1, "{said}");
            assert!(said.starts_with("filesystem: running "), "{said}");
        }
    }
}
