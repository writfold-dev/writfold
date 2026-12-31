//! Deadlock and subject-undo linting over unfolded flows (#1886).
use super::flow::Flow;
use super::flow_compose::{UnfoldError, UnfoldedStep, effective_reads, unfold};
use std::collections::BTreeMap;
use writfold_core::followed::compose::{
    DeadlockVerdict, EdgeKind, StepEdge, check_stratified, edge_ok,
};
use writfold_core::scope::in_scope;

/// One deadlock or subject-undo finding produced by `kb lint`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LintFinding {
    pub code: &'static str,
    pub message: String,
    pub help: String,
}

fn sample_path_for(pattern: &str) -> String {
    pattern
        .trim_start_matches('!')
        .replace("**", "a/b")
        .replace(['*', '?'], "x")
}

/// Conservative overlap check between two subject path globs.
pub fn patterns_overlap(a: &str, b: &str) -> bool {
    if a.starts_with('!') || b.starts_with('!') {
        return false;
    }
    if a == b {
        return true;
    }
    in_scope(&[a], &sample_path_for(b)) || in_scope(&[b], &sample_path_for(a))
}

/// Build stratification edges (`Owes` and `Undoes`) for an unfolded flow.
pub fn build_edges(
    steps: &[UnfoldedStep],
    gate_scopes: &BTreeMap<String, Vec<String>>,
) -> Vec<(StepEdge, String, String)> {
    let mut out = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        let from = u32::try_from(i).unwrap_or(u32::MAX);
        for dep in &step.owes {
            if let Some(j) = steps.iter().position(|s| &s.id == dep) {
                let to = u32::try_from(j).unwrap_or(u32::MAX);
                out.push((
                    StepEdge {
                        from,
                        to,
                        kind: EdgeKind::Owes,
                    },
                    step.id.clone(),
                    steps[j].id.clone(),
                ));
            }
        }
        if step.writes.is_empty() {
            continue;
        }
        for (j, other) in steps.iter().enumerate() {
            if i == j {
                continue;
            }
            let reads = effective_reads(other, gate_scopes);
            if step
                .writes
                .iter()
                .any(|w| reads.iter().any(|r| patterns_overlap(w, r)))
            {
                let to = u32::try_from(j).unwrap_or(u32::MAX);
                out.push((
                    StepEdge {
                        from,
                        to,
                        kind: EdgeKind::Undoes,
                    },
                    step.id.clone(),
                    other.id.clone(),
                ));
            }
        }
    }
    out
}

/// Lint a flow for `needs_flow` cycles, missing sub-flows, non-earlier owes
/// (deadlock), and later steps undoing an earlier step's subject (#1886).
pub fn lint_flow(
    flow: &Flow,
    all_flows: &[Flow],
    gate_scopes: &BTreeMap<String, Vec<String>>,
) -> Vec<LintFinding> {
    let unfolded = match unfold(&flow.id, all_flows) {
        Ok(steps) => steps,
        Err(UnfoldError::Cycle { flow: f, chain }) => {
            return vec![LintFinding {
                code: "flow.cycle",
                message: format!("flow {f} contains a cycle: {}", chain.join(" -> ")),
                help: "remove the recursive `needs_flow` edge so flows unfold to a DAG".into(),
            }];
        }
        Err(UnfoldError::MissingFlow {
            flow: f,
            step,
            missing,
        }) => {
            return vec![LintFinding {
                code: "flow.missing",
                message: format!("flow {f} step {step} needs unknown flow {missing}"),
                help: format!("declare .writfold/flows/{missing}.toml or fix `needs_flow`"),
            }];
        }
    };
    let detailed = build_edges(&unfolded, gate_scopes);
    let raw_edges: Vec<StepEdge> = detailed.iter().map(|(e, _, _)| *e).collect();
    if check_stratified(&raw_edges) == DeadlockVerdict::Stratified {
        return Vec::new();
    }
    let mut findings = Vec::new();
    for (edge, from_name, to_name) in detailed {
        match edge_ok(edge) {
            DeadlockVerdict::Stratified => {}
            DeadlockVerdict::OwesNotEarlier => findings.push(LintFinding {
                code: "flow.deadlock",
                message: format!(
                    "flow {} step {from_name} owes {to_name}, which is not an earlier step",
                    flow.id
                ),
                help: "order steps so each step owes only earlier steps".into(),
            }),
            DeadlockVerdict::UndoesEarlier => findings.push(LintFinding {
                code: "flow.subject-undo",
                message: format!(
                    "flow {} later step {from_name} writes a subject read by earlier step {to_name}",
                    flow.id
                ),
                help: "keep later step writes disjoint from earlier steps' subjects, or re-run checks after writes".into(),
            }),
        }
    }
    findings
}
