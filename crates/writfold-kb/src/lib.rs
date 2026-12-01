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
pub mod catalog;
pub mod check;
pub mod cursor;
pub mod declared;
pub mod defs;
pub mod deliver;
pub mod delta;
pub mod draft;
pub mod emit;
mod emit_json;
pub mod error;
pub mod gate;
pub mod guard;
pub mod handoff;
pub use verbs::index::index_verify_with;
pub mod hook;
pub mod index;
pub mod init;
pub mod layout;
pub mod model;
pub mod observe;
pub mod parse;
pub mod plan;
pub mod proposal;
pub mod published;
pub mod runs;
pub mod seat;
pub mod session;
pub mod shell;
pub mod stale;
pub mod store;
pub mod time;
pub mod verbs;
pub mod vocab;
pub mod watch;
pub mod workspace;
pub mod write;

/// The diagnostics model and renderer ([`writfold_core::diag`]).
pub use writfold_core::diag;

use emit::{Answer, Frame, Output};
use error::Result;
use session::Session;
use std::path::PathBuf;
use verbs::brief::Home;

/// Default and bounds of `--budget-tokens`.
pub const DEFAULT_BUDGET: usize = 1000;
pub const MAX_BUDGET: usize = 1_000_000;

/// One verb with its arguments.
#[derive(Clone, Debug)]
pub enum Verb {
    Brief {
        project: Option<String>,
        all: bool,
    },
    Context {
        target: String,
        depth: usize,
    },
    Why {
        text: String,
        sections: Vec<String>,
    },
    Stale {
        scope: Option<String>,
        offline: bool,
        cached: bool,
    },
    /// `stale [<project>|<path>] --record`: `stale`, then what the checkers
    /// said written to check receipts.
    StaleRecord {
        scope: Option<String>,
    },
    Find {
        text: String,
        filter: verbs::find::Filter,
        signatures: bool,
    },
    /// `find --each Q…`: each query answered as `find` answers it, in one
    /// process: a `query` row, then that query's rows.
    FindEach {
        texts: Vec<String>,
        filter: verbs::find::Filter,
        signatures: bool,
    },
    /// `runs --idle AGE`: open runs whose last recorded write is older
    /// than `age` seconds (`age_text` as given).
    RunsIdle {
        age: i64,
        age_text: String,
        project: Option<String>,
        plan: bool,
    },
    /// `delta --mark NAME | --since-mark NAME | --since REV`.
    Delta(delta::DeltaVerb),
    /// `find --eval [FILE]`: the query file (absolute), else
    /// `.writfold/queries.jsonl`.
    FindEval {
        file: Option<PathBuf>,
    },
    Status {
        target: String,
    },
    Impact {
        target: String,
        depth: usize,
        direction: verbs::impact::Direction,
        inferred: bool,
        /// `--manifest FILE` (#155).
        manifest: Option<PathBuf>,
    },
    Uses {
        target: String,
    },
    Timeline {
        target: String,
    },
    IndexStatus,
    IndexRebuild,
    IndexVerify,
    Runs {
        open: bool,
        project: Option<String>,
        plan: bool,
        /// `--key K` (#244): only the runs that carry this key.
        key: Option<String>,
    },
    /// `repos [--missing|--need-blobs]`: the cited repositories and their
    /// local clones, or the blobs partial clones lack (#215).
    Repos {
        missing: bool,
        need_blobs: bool,
    },
    Resume {
        run: Option<String>,
    },
    /// `resume [<run>] --packet`: the run's rows a fresh session needs,
    /// required ones first, cut to the budget, and whether nothing
    /// required was left out ([`verbs::runs::packet`]).
    Packet {
        run: Option<String>,
    },
    /// `resume <run> --here`: make the run the seat's current run (local
    /// pointers only, [`seat`]), then show it as `resume` does.
    Attach {
        run: String,
    },
    /// A write verb (`checkpoint`, `record`, `status --set`, `cite make`).
    Write(write::Write),
    /// `gate run|status|verify|lines`.
    Gate(gate::GateVerb),
    /// `guard status`: rules judged for the current run, as if matched.
    Guard(guard::GuardVerb),
    /// `deliver prepare|check|attest|waive|status` (G2; nothing is sent).
    Deliver(deliver::DeliverVerb),
    /// `plan set|use|status|advance|skip` (the run graph).
    Plan(plan::PlanVerb),
    /// `propose …` and `proposals list|show|accept|drop` (the local queue).
    Proposal(proposal::ProposalVerb),
    /// `check [<project>|<path>]`: the existing checks composed.
    /// `lint [PATH…] [--repo DIR] [--deny-warnings]`: the files a person
    /// writes, every fault reported ([`defs::lint`]).
    Lint {
        paths: Vec<PathBuf>,
        repo: Option<PathBuf>,
        deny_warnings: bool,
        /// `--records`: the records' front matter, JSON and citation
        /// tokens instead of the definition files.
        records: bool,
    },
    Check {
        scope: Option<String>,
    },
    /// `checker list` and `cite make --kind <kind> key=value …`.
    Checker(stale::checker::verb::CheckerVerb),
    /// `init [DIR] [--example NAME] [--dry-run]`: the one verb that needs
    /// no KB.
    Init(init::Init),
    /// `policy`: the policy as it is now and the current run's pin.
    Policy,
    /// `policy --paths GATE`: the paths in a gate's scope, now.
    PolicyPaths {
        gate: String,
    },
    /// `handoff check --policy REV --candidate REV [--run ID] [--repo DIR]`:
    /// the operator's required gates at the policy revision, judged on the
    /// candidate from the run's receipts (#57).
    Handoff {
        policy: String,
        candidate: String,
        run: Option<String>,
        repo: Option<PathBuf>,
    },
    /// `catalog diff|check`: asset catalogs as reviewable patches (#86).
    Catalog(catalog::CatalogVerb),
    /// `agent inspect|prepare` ([`agents`]).
    Agent(agents::AgentVerb),
    /// `vocab` and `vocab check`: the vocabulary a team declares, and every
    /// asset and relationship judged against it (#276).
    Vocab {
        check: bool,
    },
    /// `vocab check --since REV`: `vocab check`, and the state words that
    /// left their table since REV (#278).
    VocabSince {
        since: String,
    },
}

/// One invocation.
#[derive(Clone, Debug)]
pub struct Request {
    pub verb: Verb,
    pub kb: Option<PathBuf>,
    pub cwd: PathBuf,
    pub budget: usize,
    pub cursor: Option<String>,
    pub json: bool,
    /// Seconds since the epoch; `None` reads the clock.
    pub now: Option<i64>,
    /// Called after each step of the write protocol; fault tests stop the
    /// process there. Production passes [`write::no_probe`].
    pub probe: write::Probe,
}

/// Locate the KB, open its index at the current snapshot, answer, render.
/// The seat has no session: its current run is its work tree's, else the
/// clone's shared one ([`seat`]).
pub fn run(request: &Request) -> Result<Output> {
    run_as(request, None)
}

/// [`run`] for a session (`$WRITFOLD_SESSION`, read by the binary): its
/// own current-run pointer is read first and written with the others.
pub fn run_as(request: &Request, session: Option<&str>) -> Result<Output> {
    if let Verb::Init(init) = &request.verb {
        return init::execute(init, &request.cwd, request.json);
    }
    let mut ws = workspace::discover(request.kb.as_deref(), &request.cwd)?;
    ws.seat.session = seat::session_id(session);
    let now = request.now.unwrap_or_else(time::now);
    match &request.verb {
        Verb::Write(v) => return write::execute(&ws, request, v, now),
        Verb::Gate(v) => return gate::execute(&ws, request, v, now),
        Verb::Guard(guard::GuardVerb::Status) => return guard::status::execute(&ws, request, now),
        Verb::Guard(guard::GuardVerb::Ways) => return Ok(guard::status::ways(request.json)),
        Verb::Guard(guard::GuardVerb::Log { rule, since }) => {
            return guard::log_report(&ws, request, (rule.as_deref(), *since), now);
        }
        Verb::Deliver(v) => return deliver::execute(&ws, request, v, now),
        Verb::Plan(v) => return plan::execute(&ws, request, v, now),
        Verb::Proposal(v) => return proposal::execute(&ws, request, v, now),
        Verb::Checker(v) => return stale::checker::verb::execute(&ws, request, v, now),
        Verb::StaleRecord { scope } => {
            return stale::checker::record::execute(&ws, request, scope.as_deref(), now);
        }
        Verb::Delta(v) => return delta::execute(&ws, request, v, now),
        Verb::Agent(v) => return agents::execute(&ws, request, v, now),
        Verb::Lint { .. } => return defs::lint::run(&ws.root, request),
        Verb::Catalog(v) => return catalog::execute(&ws, request, v, now),
        Verb::Check { scope } => return check::execute(&ws, request, scope.as_deref(), now),
        _ => {}
    }
    let tool = match &ws.repo {
        Some(_) => Some(workspace::GitTool::locate()?),
        None => None,
    };
    let rebuild = matches!(request.verb, Verb::IndexRebuild);
    let session = Session::open(&ws, tool.as_ref(), rebuild, now)?;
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
    let (answer, name, args) = answer(&session, request)?;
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
        Verb::Brief { project, all } => {
            let (home, inferred) = match (project, all) {
                (_, true) => (Home::All, true),
                (Some(name), false) => (Home::Project(name.clone()), true),
                (None, false) => match verbs::brief::infer(session, &request.cwd)? {
                    Some(name) => (Home::Project(name), true),
                    None => (Home::All, false),
                },
            };
            let mut answer = verbs::brief::brief(session, &home, request.budget)?;
            if !inferred {
                answer.unknown = Some("no-home");
                answer.notes.push("no project matched the working directory; showing a KB-wide brief (pass a project, or --all)".into());
            }
            let scope = match home {
                Home::Project(name) => name,
                Home::All => "--all".into(),
            };
            (answer, "brief", vec![scope])
        }
        Verb::Context { target, depth } => (
            verbs::context::context(session, target, *depth)?,
            "context",
            vec![target.clone(), format!("depth={depth}")],
        ),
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
                verbs::stale::stale(session, scope.as_deref(), *offline, *cached)?,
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
        Verb::Handoff {
            policy,
            candidate,
            run,
            repo,
        } => handoff::answer(
            session,
            (policy, candidate),
            (run.as_deref(), repo.as_deref()),
            &request.cwd,
        )?,
        other => graph(session, other)?,
    })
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
            verbs::impact::answer(session, target, walk, manifest.as_deref())?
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
        Verb::IndexVerify => (
            verbs::index::verify(session, &|| {})?,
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
