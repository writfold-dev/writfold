//! Writfold KB v1: Git-native project continuity.
//!
//! The KB is plain records in Git (the prototype's layout, read unchanged).
//! A local SQLite file under the repository's Git directory is a derived
//! index, rebuilt in full whenever the observed snapshot (HEAD plus the
//! digests of dirty KB files) differs from the one it was built at. Every
//! verb returns budgeted rows, each ending in its source position, and a
//! trailer stating coverage, the KB pin and a resume cursor. Unreadable
//! files are counted and listed, never dropped. The write verbs (`write`)
//! change tracked files only through the atomic protocol and leave the
//! work tree dirty for the user to commit.
#![forbid(unsafe_code)]

pub mod agents;
pub mod at;
pub mod catalog;
pub mod check;
pub use writfold_records::cursor;
pub mod declared;
pub mod defs;
pub mod deliver;
pub mod delta;
pub mod draft;
pub mod emit;
mod emit_json;
pub mod error;
mod files;
pub mod gate;
pub mod guard;
pub mod handoff;
pub use verbs::index::{index_check_with, index_verify_with};
use writfold_records::hex;
pub mod history;
pub mod hook;
pub mod index;
pub mod init;
pub use writfold_records::layout;
pub mod matching;
pub use writfold_records::model;
pub mod observe;
pub use writfold_records::parse;
pub mod plan;
pub mod proposal;
mod request;
pub use request::{Author, Hold, Named, Offer, Request, SHELL, Verb, Withheld, withheld_line};
pub mod published;
mod recover;
pub mod report;
pub mod revision;
pub mod runs;
pub use workspace::seat;
pub mod session;
pub mod shell;
pub mod stale;
pub mod store;
pub mod time;
mod tmpdir;
pub mod verbs;
pub mod vocab;
pub mod workspace;
pub mod write;

pub use writfold_core::diag;
/// The diagnostics model and renderer ([`writfold_core::diag`]).
pub use writfold_core::query::Expect;

use emit::{Answer, Answers as _, Frame, Output};
use error::Result;
use session::Session;
use verbs::brief::Home;
use verbs::home::Inferred;

/// Default and bounds of `--budget-tokens`.
pub const DEFAULT_BUDGET: usize = 1000;
pub const MAX_BUDGET: usize = 1_000_000;

/// Locate the KB, open its index at the current snapshot, answer, render.
/// The seat has no session: its current run is its work tree's, else the
/// clone's shared one ([`seat`]).
pub fn run(request: &Request) -> Result<Output> {
    run_as(request, None)
}

/// [`run`] for a session (`$WRITFOLD_SESSION`, read by the binary): its
/// own current-run pointer is read first and written with the others.
pub fn run_as(request: &Request, session: Option<&str>) -> Result<Output> {
    let look = match only_reads(&request.verb) {
        true => workspace::look::SharedLook::for_reading_command(),
        false => workspace::look::SharedLook::default(),
    };
    seated(request, session, (false, look))
}

/// [`run`] for a hook: it waits [`index::busy::BRIEF_WAIT`] for a builder
/// of the index, builds none itself and repairs none, since a hook has
/// seconds and a build may take longer. What it could not read it says
/// ([`index::busy::why`]).
pub(crate) fn run_hook(request: &Request, look: &workspace::look::SharedLook) -> Result<Output> {
    seated(request, None, (true, look.clone()))
}

/// [`run`] as a part of a command that only reads, which has seen what
/// `look` holds (#1228).
pub(crate) fn run_seeing(request: &Request, look: &workspace::look::SharedLook) -> Result<Output> {
    seated(request, None, (false, look.clone()))
}

/// The verbs that write nothing into a tree they look at, so one
/// observation serves all their parts (#1228). A verb not named here asks
/// Git every time.
fn only_reads(verb: &Verb) -> bool {
    matches!(
        verb,
        Verb::Find { .. }
            | Verb::Why { .. }
            | Verb::Brief { .. }
            | Verb::Context { .. }
            | Verb::Status { .. }
            | Verb::Resume { .. }
            | Verb::Packet { .. }
            | Verb::Impact { .. }
            | Verb::Uses { .. }
            | Verb::Timeline { .. }
            | Verb::Path { .. }
            | Verb::Runs { .. }
            | Verb::Check { .. }
            | Verb::Guard(guard::GuardVerb::Status)
            | Verb::Gate(gate::GateVerb::Status { .. })
            | Verb::Plan(plan::PlanVerb::Status { .. })
    )
}

fn seated(
    request: &Request,
    session: Option<&str>,
    (hook, look): (bool, workspace::look::SharedLook),
) -> Result<Output> {
    if let Verb::Init(init) = &request.verb {
        return init::execute(init, &request.cwd, request.json);
    }
    let mut ws = workspace::discover(request.kb.as_deref(), &request.cwd)?;
    ws.seat.session = seat::session_id(session);
    ws.hook = hook;
    ws.look = look;
    let now = request.now.unwrap_or_else(time::now);
    let (first, reads) = match routed(&ws, request, now) {
        Some(done) => (done, false),
        None => (read(&ws, request, now, None), true),
    };
    match first {
        Err(error) if !hook && recover::damaged(&ws, &error) => {
            recover::recover(&ws, request, now, (error, reads))
        }
        done => done,
    }
}

/// The verbs with a runner of their own; `None` for the reading verbs
/// that [`read`] answers.
fn routed(ws: &workspace::Workspace, request: &Request, now: i64) -> Option<Result<Output>> {
    Some(match &request.verb {
        Verb::At { commit, verb } => at::run(ws, request, commit, verb, now),
        Verb::Write(v) => write::execute(ws, request, v, now),
        Verb::Gate(v) => gate::execute(ws, request, v, now),
        Verb::Guard(guard::GuardVerb::Status) => guard::status::execute(ws, request, now),
        Verb::Guard(guard::GuardVerb::Ways) => Ok(guard::status::ways(request.json)),
        Verb::Guard(guard::GuardVerb::Log { rule, since }) => {
            guard::log_report(ws, request, (rule.as_deref(), *since), now)
        }
        Verb::Deliver(v) => deliver::execute(ws, request, v, now),
        Verb::Plan(v) => plan::execute(ws, request, v, now),
        Verb::Proposal(v) => proposal::execute(ws, request, v, now),
        Verb::Report(v) => report::execute(ws, request, v, now),
        Verb::Checker(v) => stale::checker::verb::execute(ws, request, v, now),
        Verb::StaleRecord { scope } => {
            stale::checker::record::execute(ws, request, scope.as_deref(), now)
        }
        Verb::Delta(v) => delta::execute(ws, request, v, now),
        Verb::Agent(v) => agents::execute(ws, request, v, now),
        Verb::Lint { .. } => defs::lint::run(&ws.root, request, write::commit::said::standing(ws)),
        Verb::Catalog(v) => catalog::execute(ws, request, v, now),
        Verb::Check { scope } => check::execute(ws, request, scope.as_deref(), now),
        Verb::HandoffReceive(r) => handoff::receive::execute(ws, request, r, now),
        _ => return None,
    })
}

/// Open the index and answer a reading verb. With `recovered` (why the
/// stored index was given up, and whether this command rebuilt it, #1223)
/// the answer says so.
fn read(
    ws: &workspace::Workspace,
    request: &Request,
    now: i64,
    recovered: Option<(&str, bool)>,
) -> Result<Output> {
    let tool = match &ws.repo {
        Some(_) => Some(workspace::GitTool::locate()?),
        None => None,
    };
    let rebuild = matches!(request.verb, Verb::IndexRebuild);
    let mut session = Session::open(ws, tool.as_ref(), rebuild, now)?;
    if recovered.is_some_and(|(_, rebuilt)| rebuilt) {
        session.index = index::IndexState::Rebuilt;
    }
    if let Verb::Repos {
        need_blobs: true, ..
    } = request.verb
    {
        return Ok(Output {
            text: verbs::repos::need_blobs(&session)?,
            exit: 0,
            report: None,
            shown: None,
            drawn: None,
        });
    }
    recover::counted(&session, &request.verb)?;
    let (mut answer, name, args) = answer(&session, request)?;
    if matches!(request.verb, Verb::Brief { .. }) {
        answer.notes.extend(write::commit::said::unfinished(ws));
    }
    answer
        .notes
        .extend(recovered.map(|(why, _)| why.to_owned()));
    if let Some(tree) = &session.taken {
        let note = format!(
            "the index was taken from the work tree at {}",
            tree.display()
        );
        answer.notes.push(note);
    }
    let frame = Frame {
        verb: name.to_owned(),
        args,
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}

fn answer(session: &Session<'_>, request: &Request) -> Result<(Answer, &'static str, Vec<String>)> {
    Ok(match &request.verb {
        Verb::Brief { project, all } => brief_answer(session, request, project.as_deref(), *all)?,
        Verb::Context { target, depth } => (
            verbs::context::context(session, target, (*depth, &[]))?,
            "context",
            vec![target.clone(), format!("depth={depth}")],
        ),
        Verb::Narrowed { rels, verb } => verbs::narrowed::answer(session, rels, verb)?,
        Verb::Path {
            from,
            to,
            rels,
            direction,
            depth,
        } => verbs::path::answer(session, (from, to), rels, (*direction, *depth))?,
        Verb::VocabNext { id, run, repo } => {
            let given = (run.as_deref(), repo.as_deref());
            let mut args = vec!["next".to_owned(), id.clone()];
            args.extend(run.iter().map(|r| format!("run={r}")));
            let answer = vocab::next::answer(session, id, given, &request.cwd)?;
            (answer, "vocab", args)
        }
        Verb::Why { text, sections } => (
            verbs::why::why(session, text, sections)?,
            "why",
            vec![text.clone()],
        ),
        Verb::Stale {
            scope,
            offline,
            cached,
        } => {
            let mut args = vec![
                scope.clone().unwrap_or_default(),
                format!("offline={offline}"),
            ];
            if *cached {
                args.push("cached=true".into());
            }
            (
                verbs::stale::asked(
                    (session, &request.contain.checkers),
                    scope.as_deref(),
                    *offline,
                    *cached,
                )?,
                "stale",
                args,
            )
        }
        Verb::Resume { .. } | Verb::Packet { .. } | Verb::Attach { .. } => {
            resumed(session, request)?
        }
        Verb::Policy => (
            verbs::policy::policy(session, &request.cwd)?,
            "policy",
            Vec::new(),
        ),
        Verb::PolicyUse => (
            verbs::wired::answer(session, &request.cwd)?,
            "policy",
            vec!["--use".to_owned()],
        ),
        Verb::PolicyPaths { gate } => verbs::policy_paths::answer(session, &request.cwd, gate)?,
        Verb::Vocab { check: false } => (vocab::listing::answer(session)?, "vocab", Vec::new()),
        Verb::Vocab { check: true } => (
            vocab::check::answer(session)?,
            "vocab",
            vec!["check".to_owned()],
        ),
        Verb::VocabSince { since } => (
            vocab::since::answer(session, since)?,
            "vocab",
            vec!["check".to_owned(), "--since".to_owned(), since.clone()],
        ),
        verb @ Verb::Handoff { .. } => handoff::verb(session, verb, &request.cwd)?,
        other => graph(session, other)?,
    })
}

/// `brief`: the project (named, inferred or `--all`) and its answer.
fn brief_answer(
    session: &Session<'_>,
    request: &Request,
    project: Option<&str>,
    all: bool,
) -> Result<(Answer, &'static str, Vec<String>)> {
    let (home, inferred) = match (project, all) {
        (_, true) => (Home::All, None),
        (Some(name), false) => (Home::Project(name.to_owned()), None),
        (None, false) => match verbs::brief::infer(session, &request.cwd)? {
            Inferred::Project(name) => (Home::Project(name), None),
            other => (Home::All, Some(other)),
        },
    };
    let mut answer = verbs::brief::brief(session, &home, request.budget, all)?;
    if let Some(inferred) = inferred {
        // The KB itself is a home (#328); nothing, or two asset projects, is not.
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
}

/// `resume`, `resume --packet` and `resume --here`: one run, answered as
/// `resume`.
fn resumed(
    session: &Session<'_>,
    request: &Request,
) -> Result<(Answer, &'static str, Vec<String>)> {
    let cwd = &request.cwd;
    let ((answer, id), packet) = match &request.verb {
        Verb::Packet { run } => (
            verbs::runs::packet(session, run.as_deref(), cwd, request.budget)?,
            true,
        ),
        Verb::Attach { run } => (verbs::runs::attach(session, run, cwd)?, false),
        Verb::Resume { run } => (verbs::runs::resume(session, run.as_deref(), cwd)?, false),
        _ => (verbs::runs::resume(session, None, cwd)?, false),
    };
    let mut args = vec![id];
    if packet {
        args.push("packet".into());
    }
    Ok((answer, "resume", args))
}

/// The search, graph and housekeeping verbs.
fn graph(session: &Session<'_>, verb: &Verb) -> Result<(Answer, &'static str, Vec<String>)> {
    if let Some(found) = verbs::measured::measured(session, verb) {
        return found;
    }
    Ok(match verb {
        Verb::Find {
            text,
            filter,
            signatures,
        } => {
            let args = verbs::find::args(text, filter, *signatures);
            (
                verbs::find::find(session, text, filter, *signatures)?,
                "find",
                args,
            )
        }
        Verb::Status { target } => (
            verbs::status::status(session, target)?,
            "status",
            vec![target.clone()],
        ),
        Verb::Impact {
            target,
            depth,
            direction,
            inferred,
            manifest,
        } => {
            let walk = (*depth, *direction, *inferred);
            verbs::impact::answer(session, target, walk, (manifest.as_deref(), &[]))?
        }
        Verb::Uses { target } => (
            verbs::uses::uses(session, target)?,
            "uses",
            vec![target.clone()],
        ),
        Verb::Timeline { target } => (
            verbs::timeline::timeline(session, target)?,
            "timeline",
            vec![target.clone()],
        ),
        Verb::IndexCheck => (
            verbs::index::check(session, &|| {})?,
            "index-check",
            Vec::new(),
        ),
        Verb::IndexVerify => (
            verbs::index::verify(session, (&|| {}, &|| {}))?,
            "index-verify",
            Vec::new(),
        ),
        Verb::Runs {
            open,
            project,
            plan,
            key,
        } => {
            let mut args = vec![format!("open={open}")];
            args.extend(project.iter().map(|p| format!("project={p}")));
            args.extend(key.iter().map(|k| format!("key={k}")));
            if *plan {
                args.push("plan=true".into());
            }
            (
                verbs::runs::list(session, (*open, project.as_deref(), key.as_deref()), *plan)?,
                "runs",
                args,
            )
        }
        Verb::Repos { missing, .. } => (
            verbs::repos::repos(session, *missing)?,
            "repos",
            vec![format!("missing={missing}")],
        ),
        Verb::IndexRebuild => (verbs::index::status(session)?, "index-rebuild", Vec::new()),
        _ => (verbs::index::status(session)?, "index-status", Vec::new()),
    })
}
