//! Read-only verbs hooks run in-process without reaching up to the
//! surface dispatcher (#1395).
use crate::emit::{Answer, Answers as _, Frame, Output};
use crate::error::Result;
use crate::place::Place;
use crate::plan::PlanVerb;
use crate::runs::brief::{self, Home};
use crate::session::Session;
use crate::verbs::home::Inferred;
use crate::workspace::{GitTool, Workspace};
use std::path::Path;
use std::time::Duration;
use writfold_runtime::git::reads::{self, Reads};

/// The read-only verbs hooks run in-process.
pub(super) enum StartVerb {
    Brief,
    Packet(String),
    PlanStatus(String),
    Find { text: String, limit: usize },
}

/// One verb's text: `None` when it gave another answer than exit 0 or 2,
/// an error when it did not run (a busy index among them).
pub(super) fn verb(
    ws: &Workspace,
    cwd: &Path,
    now: i64,
    which: StartVerb,
    budget: usize,
) -> Result<Option<String>> {
    let mut hooked = ws.clone();
    hooked.hook = true;
    let output = match which {
        StartVerb::PlanStatus(run) => {
            let place = Place {
                kb: Some(ws.root.clone()),
                cwd: cwd.to_path_buf(),
                budget,
                cursor: None,
                json: false,
                now: Some(now),
            };
            let v = PlanVerb::Status {
                gates: false,
                run: Some(run),
                repo: None,
            };
            crate::plan::execute(&hooked, &place, crate::write::no_probe, &v, now)?
        }
        StartVerb::Brief => emit_session(&hooked, now, budget, |session| {
            let (home, inferred) = match brief::infer(session, cwd)? {
                Inferred::Project(name) => (Home::Project(name), None),
                other => (Home::All, Some(other)),
            };
            let mut answer = brief::brief(session, &home, budget, false)?;
            if let Some(inferred) = inferred {
                if !matches!(inferred, Inferred::Kb) {
                    answer.unknown = Some("no-home");
                }
                answer.notes.extend(inferred.note());
            }
            let scope = match home {
                Home::Project(name) => name,
                Home::All => "--all".into(),
            };
            Ok((answer, "brief", vec![scope]))
        })?,
        StartVerb::Packet(run) => emit_session(&hooked, now, budget, |session| {
            let (answer, id) = crate::runs::verb::packet(session, Some(&run), cwd, budget)?;
            Ok((answer, "resume", vec![id, "packet".into()]))
        })?,
        StartVerb::Find { text, limit } => emit_session(&hooked, now, budget, |session| {
            let filter = crate::verbs::find::Filter {
                kinds: Vec::new(),
                project: None,
                limit: Some(limit),
                context: None,
            };
            let args = crate::verbs::find::args(&text, &filter, false);
            let mut found = crate::verbs::find::find(session, &text, &filter, false)?;
            crate::proposal::search::append_find(session, &text, &mut found);
            Ok((found, "find", args))
        })?,
    };
    Ok(matches!(output.exit, 0 | 2).then_some(output.text))
}

fn emit_session<F>(hooked: &Workspace, now: i64, budget: usize, build: F) -> Result<Output>
where
    F: FnOnce(&Session<'_>) -> Result<(Answer, &'static str, Vec<String>)>,
{
    let tool = match &hooked.repo {
        Some(_) => Some(GitTool::locate()?),
        None => None,
    };
    let session = Session::open(hooked, tool.as_ref(), false, now)?;
    let (answer, verb, args) = build(&session)?;
    let frame = Frame {
        verb: verb.to_owned(),
        args,
        budget,
        cursor: None,
        json: false,
    };
    session.emit(&answer, &frame)
}

/// [`verb`] with a deadline (#69): `Err(())` when it has not answered in
/// time. The read goes on in a thread the hook then abandons. A hook
/// builds no index, so what it abandons is a read or a refresh, which
/// SQLite rolls back.
pub(super) fn verb_within(
    ws: &Workspace,
    cwd: &Path,
    now: i64,
    (which, budget): (StartVerb, usize),
    deadline: Duration,
) -> std::result::Result<Result<Option<String>>, ()> {
    let (ws, cwd) = (ws.clone(), cwd.to_path_buf());
    let (send, answer) = std::sync::mpsc::channel();
    let ends = Some(reads::abandoned(deadline));
    writfold_runtime::threads::spawn(move || {
        let _reads = Reads::until(ends);
        // The receiver is gone once the deadline passed; the late answer is
        // dropped on purpose (#69).
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a send after the deadline has no reader, by design"
        )]
        let _ = send.send(verb(&ws, &cwd, now, which, budget));
    });
    // A timeout and a dead worker both mean no brief within the deadline.
    answer.recv_timeout(deadline).map_err(drop)
}
