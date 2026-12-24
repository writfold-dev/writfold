//! G1: executable checks with pinned receipts (`writfold kb gate`).
//!
//! A gate is a command named in a small TOML definition ([`def`]). `gate
//! run` executes it on a subject repository and records one receipt in the
//! KB run ([`receipt`]); `gate status` derives each gate's obligation state
//! from the definitions and the receipts ([`status`]); `gate verify`
//! re-runs a receipt's command at its commit in a temporary worktree; `gate
//! lines` prints the receipt lines for a commit message; `gate cover`
//! records one item of a checklist gate ([`checklist`]). State is never
//! stored. The claims are mistake resistance and Git tamper evidence: a
//! receipt is a tracked file whose history Git keeps, and anyone can
//! re-run it. Nothing here signs anything or stops a determined forger.
pub mod about;
mod about_given;
mod about_named;
mod about_rows;
pub mod attempts;
pub mod base;
pub(crate) mod capture;
pub mod checklist;
pub mod contain;
pub mod def;
mod def_about;
pub mod def_accept;
pub mod def_check;
mod def_class;
#[cfg(test)]
mod def_tests;
pub(crate) mod discover;
pub mod exec;
pub(crate) mod ground;
mod ground_delivery;
pub mod group;
mod head;
pub mod inputs;
mod judged;
mod lines;
pub(crate) mod own;
pub mod pins;
pub mod places;
pub mod policy;
pub mod premises;
pub mod receipt;
pub mod record;
pub mod repos;
pub mod retain;
mod run;
mod stale;
pub(crate) use run::bound;
mod say;
pub mod set_aside;
pub mod set_aside_verb;
pub mod statement;
pub mod status;
pub mod subject;
pub mod toml;
pub mod unknown_exit;
mod verify;
mod verify_tree;

use crate::emit::{Answer, Frame, Output, Row};
use crate::error::{KbError, Result};
use crate::index::query::Rec;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::{Request, runs};
use serde_json::Value;
use status::Filings;
use std::path::{Path, PathBuf};
use subject::Subject;
use writfold_core::gate::{Standing, State};

pub use say::Say;

/// One `gate` verb.
#[derive(Clone, Debug)]
pub enum GateVerb {
    Run {
        id: String,
        run: Option<String>,
        repo: Option<PathBuf>,
        /// `--record ID`: the KB record the run is about (#295).
        record: Option<String>,
        /// `--base REV`: the change base for this receipt, in place of the
        /// definition's (#507).
        base: Option<String>,
        /// `--about NAME=VALUE`, as given (#1215).
        about: Vec<String>,
    },
    Status {
        run: Option<String>,
        repo: Option<PathBuf>,
        /// `--about NAME=VALUE`: the subject asked about (#1215).
        about: Vec<String>,
    },
    Verify {
        receipt: String,
        repo: Option<PathBuf>,
        /// `--about NAME=FILE`: the bytes of a file the receipt is about.
        about: Vec<String>,
    },
    Lines {
        run: Option<String>,
        repo: Option<PathBuf>,
        about: Vec<String>,
    },
    /// `gate attest` or `gate waive`: a statement, not a check.
    Say(Say),
    /// `gate cover`: one row about one item of a checklist gate.
    Cover(checklist::Cover),
    /// `gate cover --from`: several rows of one checklist gate, all or none.
    CoverBatch(checklist::Batch),
    /// `gate set-aside`: filings that do not read, set aside on the record.
    SetAside(set_aside_verb::SetAsideArgs),
}

/// Answer one gate verb.
pub fn execute(ws: &Workspace, request: &Request, verb: &GateVerb, now: i64) -> Result<Output> {
    if ws.repo.is_none() {
        return Err(KbError::Refused(
            "gates need a KB under Git (receipts are tracked files)".into(),
        ));
    }
    let named = match verb {
        GateVerb::Run { id, .. } | GateVerb::Say(Say { id, .. }) => Some(id),
        GateVerb::Cover(checklist::Cover { gate, .. })
        | GateVerb::CoverBatch(checklist::Batch { gate, .. }) => Some(gate),
        _ => None,
    };
    if let Some(word) = named.filter(|w| crate::deliver::step::mode_of(w).is_some()) {
        return Err(KbError::Refused(format!(
            "{word} is a delivery, not a gate: use writfold kb deliver check|attest|waive"
        )));
    }
    let tool = GitTool::locate()?;
    match verb {
        GateVerb::Run {
            id,
            run,
            repo,
            record,
            base,
            about,
        } => {
            let named = (run.as_deref(), id.as_str());
            let flags = (record.as_deref(), base.as_deref());
            let at = (repo.as_deref(), flags, about.as_slice());
            run::run(ws, &tool, request, named, at, now)
        }
        GateVerb::Say(say) => say::record(ws, &tool, request, say, now),
        GateVerb::Cover(cover) => checklist::write::record(ws, &tool, request, cover, now),
        GateVerb::CoverBatch(b) => checklist::batch::record(ws, &tool, request, b, now),
        GateVerb::SetAside(a) => set_aside_verb::record(ws, &tool, request, a, now),
        GateVerb::Verify {
            receipt,
            repo,
            about,
        } => {
            let at = (repo.as_deref(), about.as_slice());
            verify::verify(ws, &tool, request, receipt, at, now)
        }
        GateVerb::Status { run, repo, about } => {
            let session = Session::open(ws, Some(&tool), false, now)?;
            let rec = target(&session, run.as_deref())?;
            let at = (repo.as_deref(), about.as_slice());
            let (answer, subject) = report(&session, &rec, at, &request.cwd)?;
            let frame = frame(request, "gate-status", vec![rec.id.clone(), subject]);
            session.emit(&answer, &frame)
        }
        GateVerb::Lines { run, repo, about } => {
            let session = Session::open(ws, Some(&tool), false, now)?;
            let rec = target(&session, run.as_deref())?;
            let at = (repo.as_deref(), about.as_slice());
            lines::lines(&session, &rec, at, &request.cwd)
        }
    }
}

pub(crate) fn frame(request: &Request, verb: &str, args: Vec<String>) -> Frame {
    Frame {
        verb: verb.to_owned(),
        args,
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    }
}

/// The run named, else the current-run pointer.
pub(crate) fn target(session: &Session<'_>, named: Option<&str>) -> Result<Rec> {
    crate::write::run::target(session, named)
}

/// The run's recorded worktree (a local path from its sidecar), if any.
pub(crate) fn recorded(session: &Session<'_>, rec: &Rec) -> Option<String> {
    let (_, map) = runs::sidecar(session, rec)?;
    map.get("worktree")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

pub(crate) fn locate(
    session: &Session<'_>,
    rec: &Rec,
    repo: Option<&Path>,
    cwd: &Path,
) -> Result<Option<Subject>> {
    let git = session
        .git
        .as_ref()
        .ok_or_else(|| KbError::Refused("gates need Git".into()))?;
    subject::locate(
        session.ws,
        git,
        repo,
        cwd,
        recorded(session, rec).as_deref(),
    )
}

/// The status answer for a run, and the subject's name.
fn report(
    session: &Session<'_>,
    rec: &Rec,
    (repo, about): (Option<&Path>, &[String]),
    cwd: &Path,
) -> Result<(Answer, String)> {
    let Some(subject) = locate(session, rec, repo, cwd)? else {
        return Err(KbError::Refused(
            "no subject repository: run inside one, or pass --repo DIR".into(),
        ));
    };
    let mut answer = Answer::default();
    let mut filings = Filings::for_run(session, rec)?;
    filings.asked = ask(session, &subject.top, about, cwd)?;
    let (rows, counts, note, diagnostics) = gate_rows(session, &filings, &subject)?;
    answer.report = Some(diagnostics);
    let owed = &filings.owed;
    let words: Vec<&str> = owed.deliveries.iter().map(|(w, _)| w.as_str()).collect();
    if rows.is_empty() {
        answer.unknown = Some("no-gates");
        answer.notes.push(match &owed.gates {
            Some(ids) if ids.is_empty() && !words.is_empty() => format!(
                "no gate is owed here: the run's plan names only deliveries ({}), judged at their steps: writfold kb plan status",
                words.join(", ")
            ),
            _ => none_owed(session, owed, &subject),
        });
    } else if !words.is_empty() {
        let at: Vec<String> = owed
            .deliveries
            .iter()
            .map(|(w, s)| format!("{w} at {s}"))
            .collect();
        answer.notes.push(format!(
            "the plan also owes {}; a delivery is judged at its step: writfold kb plan status",
            at.join(", ")
        ));
    }
    answer.rows = rows;
    answer.counts = counts;
    answer.notes.extend(note);
    answer.notes.push(format!(
        "receipts of run {} for {}; state is derived on every read, never stored",
        rec.id, subject.name
    ));
    Ok((answer, subject.name))
}

/// `review about pr=org/repo#12 [failed]` for each gate of the run that is
/// owed for a subject. Empty when nothing can be judged: `gate status`
/// says why.
pub(crate) fn owed_about(ws: &Workspace, run: &str, cwd: &Path, now: Option<i64>) -> Vec<String> {
    let judged = || -> Result<Vec<String>> {
        let tool = GitTool::locate()?;
        let now = now.unwrap_or_else(crate::time::now);
        let session = Session::open(ws, Some(&tool), false, now)?;
        let rec = target(&session, Some(run))?;
        let Some(subject) = locate(&session, &rec, None, cwd)? else {
            return Ok(Vec::new());
        };
        let filings = Filings::for_run(&session, &rec)?;
        let report = status::judge(&session, &subject, &filings)?;
        Ok((report.gates.iter())
            .filter(|j| j.subjects.is_some() && !j.met())
            .map(|j| format!("{} [{}]", j.label(), policy::shown(j)))
            .collect())
    };
    judged().unwrap_or_default()
}

/// Resolve a reader's `--about` flags against every defined gate (#1215).
fn ask(session: &Session<'_>, top: &Path, about: &[String], cwd: &Path) -> Result<about::Asked> {
    if about.is_empty() {
        return Ok(about::Asked::default());
    }
    let gates = def::all(&session.ws.root, Some(top)).0;
    about::Asked::read(about, gates.iter(), "no gate", (cwd, top))
}

/// Why `gate status` shows no gate: none is defined, or the run's plan
/// names none of those that are.
fn none_owed(session: &Session<'_>, owed: &status::Owed, subject: &Subject) -> String {
    let defined = def::all(&session.ws.root, Some(&subject.top)).0.len();
    let planned_none = owed.gates.as_ref().is_some_and(Vec::is_empty);
    match planned_none && defined > 0 {
        true => format!("no gate is owed: the run's plan names none ({defined} defined)"),
        false => format!(
            "no gates defined: add {}/<id>.toml to the KB root or {}",
            def::DIR,
            subject.name
        ),
    }
}

/// Trailer counts by state.
type Counts = Vec<(&'static str, usize)>;
type Rows = (Vec<Row>, Counts, Option<String>, crate::diag::Report);

fn gate_rows(session: &Session<'_>, filings: &Filings, subject: &Subject) -> Result<Rows> {
    let git = session
        .git
        .as_ref()
        .ok_or_else(|| KbError::Refused("gates need Git".into()))?;
    let report = status::judge(session, subject, filings)?;
    let rows = status::rows(git, subject, &report, filings)?;
    let diagnostics = report.diagnostics();
    Ok((
        rows,
        counts(&report, filings),
        report.recorded_note(),
        diagnostics,
    ))
}

/// The gate rows `resume` shows for a run, or why there are none. Quiet
/// when no gate is defined anywhere.
pub fn resume_rows(session: &Session<'_>, rec: &Rec, cwd: &Path) -> (Vec<Row>, Vec<String>) {
    let subject = match locate(session, rec, None, cwd) {
        Ok(subject) => subject,
        Err(error) => return (Vec::new(), vec![format!("gates: {error}")]),
    };
    let Some(subject) = subject else {
        let (defined, _) = def::all(&session.ws.root, None);
        return match defined.iter().all(def::Definition::on_candidate) {
            true => (Vec::new(), Vec::new()),
            false => (
                Vec::new(),
                vec![
                    "gates: no subject repository here; see writfold kb gate status --repo DIR"
                        .into(),
                ],
            ),
        };
    };
    let (defined, problems) = def::all(&session.ws.root, Some(&subject.top));
    if defined.iter().all(def::Definition::on_candidate) && problems.is_empty() {
        return (Vec::new(), Vec::new());
    }
    match Filings::for_run(session, rec).and_then(|f| gate_rows(session, &f, &subject)) {
        Ok((rows, ..)) => (rows, Vec::new()),
        Err(error) => (Vec::new(), vec![format!("gates: {error}")]),
    }
}

/// Counts by standing for the trailer, in a fixed order; invalid
/// receipts, statements and definitions are counted together.
fn counts(report: &status::Report<'_>, filings: &Filings) -> Vec<(&'static str, usize)> {
    let count = |s: Standing| report.gates.iter().filter(|j| j.standing == s).count();
    // A met word the gate's `accept` leaves out is owed; counted only when
    // there is one, so trailers without a policy are unchanged.
    let refused = report.gates.iter().filter(|j| j.not_accepted()).count();
    let mut out = vec![
        ("gates", report.gates.len()),
        ("satisfied", count(Standing::Checked(State::Satisfied))),
        ("open", count(Standing::Checked(State::Open))),
        ("stale", count(Standing::Checked(State::Stale))),
        ("failed", count(Standing::Checked(State::Failed))),
        ("unknown", count(Standing::Checked(State::Unknown))),
        ("attested", count(Standing::Attested)),
        ("waived", count(Standing::Waived)),
        (
            "invalid",
            filings.unread_paths().len()
                + filings
                    .set_asides
                    .iter()
                    .filter(|f| f.parsed.is_err())
                    .count()
                + report.problems.len(),
        ),
    ];
    // Unread filings set aside on the record (#240); only when any.
    let set_aside = filings.accounted().1;
    if set_aside > 0 {
        out.push(("set_aside", set_aside));
    }
    if refused > 0 {
        out.push(("not-accepted", refused));
    }
    // References that back more than one checklist item (report only,
    // #232); counted only when there is one.
    let mut shared = std::collections::BTreeSet::new();
    for view in report.gates.iter().filter_map(|j| j.checklist.as_ref()) {
        for more in view.entries.iter().flat_map(|e| &e.bound) {
            if more.flags.iter().any(|f| f == "shared") {
                shared.insert(more.path.clone().unwrap_or_else(|| more.text.clone()));
            }
        }
    }
    if !shared.is_empty() {
        out.push(("shared", shared.len()));
    }
    // Items whose row cites a file that is not here (#239); only when any.
    let dangling = (report.gates.iter().filter_map(|j| j.checklist.as_ref()))
        .flat_map(|v| &v.entries)
        .filter(|e| e.dangling())
        .count();
    if dangling > 0 {
        out.push(("dangling", dangling));
    }
    out
}
