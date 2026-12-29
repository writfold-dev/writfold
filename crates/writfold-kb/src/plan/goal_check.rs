//! Gate consults for goals (#1603) and plan consult re-exports (#1652):
//! wires all 14 pure kernels in [`writfold_core::native::goal::plan`] to
//! real KB run, gate, receipt, and plan folds.
mod plan;
pub use plan::{FoldedPlan, fold_plan};

use crate::gate::status::{self, Filings};
use crate::runs;
use crate::session::Session;
use crate::time;
use crate::workspace::{GitTool, Workspace};
use std::path::Path;
use writfold_core::gate::{Standing, State};
use writfold_core::guard::Fact;
use writfold_core::native::goal::plan as gp;

/// Stable 64-bit identifier hash (FNV-1a) mapping string run/step IDs onto
/// `u64` kernel IDs without loss across journal persistence.
pub fn id_hash(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Gate evidence report for `/goal gate:<id>` and `/goal gates` (#1603).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GateReport {
    pub run_id: Option<String>,
    pub fact: Fact,
    /// True iff every deciding receipt was filed strictly after `approved_at`.
    pub fresh: bool,
    pub receipts: Vec<String>,
    pub details: Vec<String>,
    pub count: usize,
}

impl GateReport {
    fn unknown(why: impl Into<String>) -> Self {
        GateReport {
            run_id: None,
            fact: Fact::Unknown,
            fresh: false,
            receipts: Vec::new(),
            details: vec![why.into()],
            count: 0,
        }
    }
}

/// Count how many gates the current run owes before opening a `/goal gates`
/// box (#1603). Returns `(run_id, owed_count, already_met)`.
pub fn owed_gates(ws: &Workspace, cwd: &Path, now: i64) -> Result<(String, usize, bool), String> {
    let tool = GitTool::locate().map_err(|e| format!("cannot open git: {e}"))?;
    let session = Session::open(ws, Some(&tool), false, now)
        .map_err(|e| format!("cannot read the KB: {e}"))?;
    let found = runs::found_at(&session, cwd).ok_or_else(|| "no current KB run".to_owned())?;
    let rec = crate::index::query::record(&session.conn, &found.id)
        .map_err(|e| format!("cannot read run: {e}"))?
        .ok_or_else(|| format!("run {} not found", found.id))?;
    let subject = crate::gate::locate(&session, &rec, None, cwd)
        .map_err(|e| format!("cannot find subject repository: {e}"))?
        .ok_or_else(|| "no subject repository here".to_owned())?;
    let filings =
        Filings::for_run(&session, &rec).map_err(|e| format!("cannot read filings: {e}"))?;
    let report = status::judge(&session, &subject, &filings)
        .map_err(|e| format!("cannot judge gates: {e}"))?;
    let owed: Vec<_> = report
        .gates
        .iter()
        .filter(|g| {
            filings
                .owed
                .gates
                .as_ref()
                .is_none_or(|list| list.contains(&g.definition.id))
        })
        .collect();
    let standings: Vec<Option<Standing>> = owed.iter().map(|g| Some(g.standing)).collect();
    let already_met = gp::gates_fact(&standings) == Fact::Met;
    Ok((rec.id, owed.len(), already_met))
}

/// Judge `/goal gate:<id>` (`gate_id = Some(id)`) or `/goal gates` (`None`)
/// against receipts filed after `approved_at` (#1603).
pub fn check_gates(
    ws: &Workspace,
    cwd: &Path,
    run: Option<&str>,
    gate_id: Option<&str>,
    approved_at: i64,
    now: i64,
) -> GateReport {
    let Ok(tool) = GitTool::locate() else {
        return GateReport::unknown("git is unavailable to judge gates");
    };
    let Ok(session) = Session::open(ws, Some(&tool), false, now) else {
        return GateReport::unknown("cannot read the KB to judge gates");
    };
    let rec = match run {
        Some(id) => crate::index::query::record(&session.conn, id)
            .ok()
            .flatten(),
        None => runs::found_at(&session, cwd).and_then(|f| {
            crate::index::query::record(&session.conn, &f.id)
                .ok()
                .flatten()
        }),
    };
    let Some(rec) = rec else {
        return GateReport::unknown("the goal's KB run could not be read");
    };
    let Ok(Some(subject)) = crate::gate::locate(&session, &rec, None, cwd) else {
        return GateReport::unknown("no subject repository to judge gates");
    };
    let Ok(filings) = Filings::for_run(&session, &rec) else {
        return GateReport::unknown("cannot read gate filings");
    };
    let Ok(report) = status::judge(&session, &subject, &filings) else {
        return GateReport::unknown("cannot judge gates");
    };
    evaluate_gate_targets(&rec.id, &report.gates, &filings, gate_id, approved_at)
}

type GateTarget<'a> = (&'a str, Standing, Option<(&'a str, &'a str)>);

fn evaluate_gate_targets(
    run_id: &str,
    gates: &[status::Judged<'_>],
    filings: &Filings,
    gate_id: Option<&str>,
    approved_at: i64,
) -> GateReport {
    let mut missing_id = None;
    let targets: Vec<GateTarget<'_>> = match gate_id {
        Some(id) => match gates.iter().find(|g| g.definition.id == id) {
            Some(g) => vec![(
                g.definition.id.as_str(),
                g.standing,
                g.receipt
                    .map(|(f, r)| (f.path.as_str(), r.recorded.as_str())),
            )],
            None => {
                missing_id = Some(id);
                Vec::new()
            }
        },
        None => gates
            .iter()
            .filter(|g| {
                filings
                    .owed
                    .gates
                    .as_ref()
                    .is_none_or(|list| list.contains(&g.definition.id))
            })
            .map(|g| {
                (
                    g.definition.id.as_str(),
                    g.standing,
                    g.receipt
                        .map(|(f, r)| (f.path.as_str(), r.recorded.as_str())),
                )
            })
            .collect(),
    };
    judge_targets(run_id, &targets, missing_id, approved_at)
}

pub(super) fn judge_targets(
    run_id: &str,
    targets: &[GateTarget<'_>],
    missing_id: Option<&str>,
    approved_at: i64,
) -> GateReport {
    let mut standings: Vec<Option<Standing>> = Vec::new();
    let mut receipts = Vec::new();
    let mut details = Vec::new();
    let mut all_fresh = true;

    if let Some(id) = missing_id {
        standings.push(None);
        details.push(format!("gate:{id} is not defined or could not be judged"));
    }

    for (id, raw_standing, receipt) in targets {
        let standing = Some(*raw_standing);
        standings.push(standing);
        if gp::passes(standing) {
            if let Some((path, recorded_text)) = receipt {
                let recorded = time::parse(recorded_text).unwrap_or(0);
                if recorded > approved_at {
                    receipts.push((*path).to_owned());
                } else {
                    all_fresh = false;
                    details.push(format!(
                        "gate:{id} passed before the goal was approved ({path}) and must pass again"
                    ));
                }
            } else {
                all_fresh = false;
                details.push(format!("gate:{id} has no deciding receipt"));
            }
        } else {
            all_fresh = false;
            details.push(not_passed_detail(id, *raw_standing));
        }
    }

    let fact = gp::gates_fact(&standings);
    let fresh = fact == Fact::Met && all_fresh && !receipts.is_empty();
    GateReport {
        run_id: Some(run_id.to_owned()),
        fact,
        fresh,
        receipts,
        details,
        count: targets.len(),
    }
}

fn not_passed_detail(id: &str, standing: Standing) -> String {
    match standing {
        Standing::Attested => {
            format!("gate:{id} stands on a statement (attested), not a passing receipt")
        }
        Standing::Waived => format!("gate:{id} is waived, not a passing receipt"),
        Standing::Checked(State::Failed) => format!("gate:{id} failed"),
        Standing::Checked(State::Stale) => format!("gate:{id} is stale"),
        Standing::Checked(State::Open) => format!("gate:{id} is open"),
        Standing::Checked(State::Unknown) => format!("gate:{id} is unknown"),
        Standing::Checked(State::Satisfied) => format!("gate:{id} passed"),
    }
}

#[cfg(test)]
mod tests;
