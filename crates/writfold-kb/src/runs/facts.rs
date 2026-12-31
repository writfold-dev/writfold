//! Typed `Facts` provider owned by `run` (#1394): one typed boundary through
//! which `guard` reads run, gate, plan, delivery, and invocation facts without
//! reaching into `gate`, `plan`, `deliver`, or `agents` internals, plus the
//! declared KB path families each fact is derived from.
mod plan_facts;

#[cfg(test)]
pub(crate) use plan_facts::Account;
pub use plan_facts::{PlanFreshStatus, StepStatus, read_closed, read_plan_fresh, read_step};

use crate::agents::invocation;
use crate::deliver::{
    candidate, found as deliver_found, recheck, status as deliver_status, withdraw,
};
use crate::gate::status::{self, Filings, Judged as JudgedGate};
use crate::gate::waived::{self, Waived};
use crate::index::query::Rec;
use crate::plan;
use crate::runs;
use crate::session::Session;
use crate::subject::Subject;
use crate::workspace::seat;
use std::path::Path;
use writfold_core::gate::Standing;

/// Directory holding gate definitions, for undefined-gate guidance.
pub const GATES_DIR: &str = crate::gate::def::DIR;

/// One gate as it stands for a guard requirement.
#[derive(Clone, Debug)]
pub struct GateLine {
    pub id: String,
    pub met: bool,
    pub line: String,
    pub waived: Option<Waived>,
    /// The receipt or statement its standing rests on, when one does.
    pub basis: Option<String>,
}

/// The gate lines, the gates the plan owes (`None` without a plan), the
/// invalid filings, and the deliveries the plan owes.
pub type JudgedGates = (
    Vec<GateLine>,
    Option<Vec<String>>,
    usize,
    Vec<(String, String)>,
);

/// One live delivery candidate: its mode and readiness.
#[derive(Clone, Debug)]
pub struct LiveCandidate {
    pub id: String,
    pub mode: Option<String>,
    pub ready: Option<bool>,
}

/// The run's live delivery candidates, read once for any mode asked.
#[derive(Clone, Debug)]
pub struct DeliveryFound {
    pub live: Vec<LiveCandidate>,
    /// Whether the candidate directory could be listed.
    pub listed: bool,
}

/// Whether every invocation record read, and each invocation's profile and state.
pub type PreparedFound = (bool, Vec<(String, &'static str)>);

/// The closed set of fact families `guard` may require (#1394).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FactKind {
    RunCurrent,
    GatesMet,
    Gate,
    CheckpointFresh,
    SitesWhole,
    ClosedWhenDone,
    StepMet,
    StepSettled,
    PlanFresh,
    Saw,
    Published,
    Never,
    Prepared,
    DeliveryReady,
    RecordSettled,
}

/// KB-relative path prefixes (and special markers) each fact family is derived
/// from (#1394). A file under the KB whose path matches none of a fact's
/// prefixes cannot change that fact's decision.
pub fn derived_paths(kind: FactKind) -> &'static [&'static str] {
    match kind {
        FactKind::RunCurrent => &["runs/"],
        FactKind::GatesMet | FactKind::Gate => &[
            "runs/",
            ".writfold/gates/",
            ".writfold/sources/",
            ".writfold/vocabulary/",
            "inventory/",
            "proposals/",
            "ktlo/",
            "investigations/",
            "signatures/",
            "runbooks/",
            "corrections/",
            "",
        ],
        FactKind::CheckpointFresh => &["runs/"],
        FactKind::SitesWhole | FactKind::Saw | FactKind::Published | FactKind::Never => &[],
        FactKind::ClosedWhenDone
        | FactKind::StepMet
        | FactKind::StepSettled
        | FactKind::PlanFresh => &[
            "runs/",
            ".writfold/gates/",
            ".writfold/plans/",
            ".writfold/policy/",
            ".writfold/sources/",
            ".writfold/vocabulary/",
            ".writfold/deliveries/",
            ".writfold/agents/",
            "",
        ],
        FactKind::Prepared => &["runs/"],
        FactKind::DeliveryReady => &[
            "runs/",
            ".writfold/deliveries/",
            ".writfold/gates/",
            ".writfold/agents/",
            ".writfold/sources/",
            ".writfold/vocabulary/",
            "",
        ],
        FactKind::RecordSettled => &[
            "runs/",
            ".writfold/gates/",
            ".writfold/kept-acceptances.json",
            "inventory/",
            "proposals/",
            "ktlo/",
            "investigations/",
            "signatures/",
            "runbooks/",
            "corrections/",
            "",
        ],
    }
}

/// Whether a KB-relative `path` is covered by `derived_paths(kind)`.
pub fn path_affects(kind: FactKind, path: &str) -> bool {
    derived_paths(kind)
        .iter()
        .any(|prefix| prefix.is_empty() || path.starts_with(prefix))
}

/// The current run pointer at `cwd`, or the session pointer when `cwd` is absent.
pub fn current_run(session: &Session<'_>, cwd: Option<&Path>) -> Option<seat::Found> {
    match cwd {
        Some(dir) => runs::found_at(session, dir),
        None => {
            crate::declared::applies::current_known(session.ws, &session.ws.seat).map(|(f, _)| f)
        }
    }
}

/// The effective state (`open`, `closed`, …) of `rec`.
pub fn run_state(session: &Session<'_>, rec: &Rec) -> String {
    runs::state(session, rec)
}

/// Whether another run besides `id` is open in the KB.
pub fn others_open(session: &Session<'_>, id: &str) -> bool {
    runs::others_open(session, id)
}

/// The subject repository name recorded for `rec`, if any.
pub fn recorded_subject(session: &Session<'_>, rec: &Rec) -> Option<String> {
    crate::gate::recorded(session, rec)
}

/// Judge every defined gate of `rec` on `subject`, as `gate status`.
pub fn judge_gates(
    session: &Session<'_>,
    rec: &Rec,
    subject: &Subject,
) -> Result<JudgedGates, String> {
    let git = session.git.as_ref().ok_or("gates need Git")?;
    let mut filings = Filings::read(&session.ws.root, &runs::dir(rec), &rec.id);
    let unread = |e: crate::error::KbError| format!("cannot judge the gates ({e})");
    let owed = plan::owed(session, rec).map_err(unread)?;
    filings.owed.records = owed.records;
    let report = status::judge(session, subject, &filings).map_err(unread)?;
    let rows = status::rows(git, subject, &report, &filings).map_err(unread)?;
    let lines = report
        .gates
        .iter()
        .map(|j| {
            let id = j.definition.id.clone();
            let next = rows
                .iter()
                .find(|r| r.id == id && r.status.as_deref() != Some("invalid"))
                .and_then(|r| r.more.iter().find(|m| m.label == "next"))
                .map(|m| format!("; next: {}", m.text))
                .unwrap_or_default();
            GateLine {
                line: format!("gate {id} [{}]{next}", crate::gate::policy::shown(j)),
                met: j.met(),
                waived: waived::of(j),
                basis: basis(j),
                id,
            }
        })
        .collect();
    let invalid = filings.invalid() + report.problems.len();
    Ok((lines, owed.gates, invalid, owed.deliveries))
}

fn basis(j: &JudgedGate<'_>) -> Option<String> {
    match j.standing {
        Standing::Attested => j.statements.attested.map(|(f, _)| f.path.clone()),
        Standing::Waived => j.statements.waived.map(|(f, _)| f.path.clone()),
        Standing::Checked(_) => j.receipt.map(|(f, _)| f.path.clone()),
    }
}

/// The run's live delivery candidates and their readiness.
pub fn read_deliveries(session: &Session<'_>, rec: &Rec) -> DeliveryFound {
    let root = &session.ws.root;
    let run_dir = runs::dir(rec);
    let listed = match std::fs::read_dir(root.join(&run_dir)) {
        Ok(_) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    let cands = candidate::list(root, &run_dir, &rec.id);
    let live = cands
        .iter()
        .filter(|c| withdraw::of(root, c, &rec.id).is_none())
        .map(|c| {
            let mode = c.manifest.as_ref().ok().map(|m| m.mode.clone());
            let ready = mode.as_ref().and_then(|_| {
                let filings = deliver_status::Filings::read(root, c, &rec.id);
                let judged = recheck::judged(session, c, &filings).ok()?;
                Some(deliver_status::ready(&judged))
            });
            LiveCandidate {
                id: c.id.clone(),
                mode,
                ready,
            }
        })
        .collect();
    DeliveryFound { live, listed }
}

/// All delivery candidates of `rec`, for the outbound delivery guard.
pub fn delivery_candidates(session: &Session<'_>, rec: &Rec) -> Vec<deliver_found::Found> {
    deliver_found::all(session, rec)
}

/// The run's invocations and their states (`prepared`, …).
pub fn read_prepared(root: &Path, rec: &Rec) -> PreparedFound {
    let run_dir = runs::dir(rec);
    let listed = match std::fs::read_dir(root.join(&run_dir).join(invocation::DIR)) {
        Ok(_) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    let found = invocation::list(root, &run_dir, &rec.id);
    let cands = candidate::list(root, &run_dir, &rec.id);
    let withdrawn = withdraw::ids(root, &cands, &rec.id);
    let whole = listed && found.iter().all(|f| f.record.is_ok());
    let states = (found.iter())
        .filter_map(|f| {
            let r = f.record.as_ref().ok()?;
            Some((
                r.agent.clone(),
                invocation::state(&found, &cands, &withdrawn, &f.id),
            ))
        })
        .collect();
    (whole, states)
}

/// Judge each needed gate for `agent prepare` (#154) using the same gate
/// standings as `guard::require`.
pub(crate) fn judge_needs(
    session: &Session<'_>,
    rec: &Rec,
    subject: Option<Subject>,
    ids: &[String],
) -> Vec<(writfold_core::guard::Fact, String, Option<String>)> {
    use writfold_core::guard::require::{Looked, gate_fact};
    if ids.is_empty() {
        return Vec::new();
    }
    let judged = match &subject {
        Some(subject) => judge_gates(session, rec, subject),
        None => Err("no subject repository here".into()),
    };
    ids.iter()
        .map(|id| match &judged {
            Err(why) => (gate_fact(Looked::Failed, false, false), why.clone(), None),
            Ok((lines, ..)) => match lines.iter().find(|g| &g.id == id) {
                Some(g) => (
                    gate_fact(Looked::Read, true, g.met),
                    if g.met { String::new() } else { g.line.clone() },
                    g.basis.clone(),
                ),
                None => (
                    gate_fact(Looked::Read, false, false),
                    format!(
                        "gate {id} [undefined]; next: define {GATES_DIR}/{id}.toml in the KB root or the repository"
                    ),
                    None,
                ),
            },
        })
        .collect()
}
