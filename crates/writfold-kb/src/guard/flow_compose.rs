//! Followed flows step 4 (#1886): recursive `needs flow NAME` unfolding with
//! cycle refusal, host-loaded step skills and gate timing, write-triggered
//! re-opening of earlier checks, and guaranteed-allowed next-step naming.
use super::flow::{Flow, StepDef};
pub use super::flow_lint::{LintFinding, build_edges, lint_flow, patterns_overlap};
use super::followed::{SessionFlow, record_step, trace_events};
use crate::workspace::Workspace;
use std::collections::BTreeMap;
use writfold_core::followed::compose::{
    GateTrigger, StepEdge, first_unmet_dep, flow_cycle, host_gate_runs, next_allowed_step,
};
use writfold_core::followed::step_stands;
use writfold_core::scope::in_scope;

/// One step after recursively unfolding `needs_flow`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnfoldedStep {
    pub id: String,
    pub source_flow: String,
    pub skill: Option<String>,
    pub gates: Vec<String>,
    pub owes: Vec<String>,
    pub reads: Vec<String>,
    pub writes: Vec<String>,
}

/// Refusal when unfolding a flow's `needs_flow` references.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UnfoldError {
    Cycle {
        flow: String,
        chain: Vec<String>,
    },
    MissingFlow {
        flow: String,
        step: String,
        missing: String,
    },
}

/// What the host should do for the current step of an active flow.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HostStepPlan {
    pub step_id: Option<String>,
    pub load_skill: Option<String>,
    pub run_gates: Vec<String>,
}

fn declared_steps(flow: &Flow) -> Vec<StepDef> {
    if !flow.step_defs.is_empty() {
        return flow.step_defs.clone();
    }
    let names: Vec<String> = if !flow.steps.is_empty() {
        flow.steps.clone()
    } else {
        flow.rows.iter().map(|r| r.id.clone()).collect()
    };
    names
        .iter()
        .enumerate()
        .map(|(idx, id)| StepDef {
            id: id.clone(),
            owes: if idx > 0 {
                vec![names[idx - 1].clone()]
            } else {
                Vec::new()
            },
            ..StepDef::default()
        })
        .collect()
}

fn prefix_id(prefix: &str, id: &str) -> String {
    if prefix.is_empty() {
        id.to_owned()
    } else {
        format!("{prefix}/{id}")
    }
}

/// Recursively unfold `root_id` across `all_flows`, refusing any cycle via
/// the proved [`flow_cycle`] kernel.
pub fn unfold(root_id: &str, all_flows: &[Flow]) -> Result<Vec<UnfoldedStep>, UnfoldError> {
    let Some(root_idx) = all_flows.iter().position(|f| f.id == root_id) else {
        return Err(UnfoldError::MissingFlow {
            flow: root_id.to_owned(),
            step: root_id.to_owned(),
            missing: root_id.to_owned(),
        });
    };
    let (mut stack, mut names) = (Vec::new(), Vec::new());
    unfold_at(root_idx, "", all_flows, &mut stack, &mut names)
}

fn unfold_at(
    flow_idx: usize,
    prefix: &str,
    all_flows: &[Flow],
    stack: &mut Vec<u32>,
    names: &mut Vec<String>,
) -> Result<Vec<UnfoldedStep>, UnfoldError> {
    let idx_u32 = u32::try_from(flow_idx).unwrap_or(u32::MAX);
    let flow = &all_flows[flow_idx];
    if flow_cycle(idx_u32, stack) {
        let mut chain = names.clone();
        chain.push(flow.id.clone());
        return Err(UnfoldError::Cycle {
            flow: flow.id.clone(),
            chain,
        });
    }
    stack.push(idx_u32);
    names.push(flow.id.clone());
    let defs = declared_steps(flow);
    let mut expanded: Vec<(String, Vec<UnfoldedStep>)> = Vec::with_capacity(defs.len());
    for def in &defs {
        let qualified = prefix_id(prefix, &def.id);
        if let Some(sub_id) = &def.needs_flow {
            let Some(sub_idx) = all_flows.iter().position(|f| &f.id == sub_id) else {
                stack.pop();
                names.pop();
                return Err(UnfoldError::MissingFlow {
                    flow: flow.id.clone(),
                    step: def.id.clone(),
                    missing: sub_id.clone(),
                });
            };
            let mut sub_steps = unfold_at(sub_idx, &qualified, all_flows, stack, names)?;
            for s in &mut sub_steps {
                s.writes.extend(def.writes.iter().cloned());
                s.reads.extend(def.reads.iter().cloned());
            }
            expanded.push((def.id.clone(), sub_steps));
        } else {
            expanded.push((
                def.id.clone(),
                vec![UnfoldedStep {
                    id: qualified,
                    source_flow: flow.id.clone(),
                    skill: def.skill.clone(),
                    gates: def.gates.clone(),
                    owes: Vec::new(),
                    reads: def.reads.clone(),
                    writes: def.writes.clone(),
                }],
            ));
        }
    }
    let out = wire_unfolded_owes(&defs, expanded);
    stack.pop();
    names.pop();
    Ok(out)
}

fn wire_unfolded_owes(
    defs: &[StepDef],
    expanded: Vec<(String, Vec<UnfoldedStep>)>,
) -> Vec<UnfoldedStep> {
    let mut terminals: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (local_id, steps) in &expanded {
        if let Some(last) = steps.last() {
            terminals.insert(local_id.clone(), vec![last.id.clone()]);
        }
    }
    let mut out = Vec::new();
    for (def, (_, mut steps)) in defs.iter().zip(expanded) {
        let mut resolved_owes = Vec::new();
        for dep in &def.owes {
            if let Some(terms) = terminals.get(dep) {
                resolved_owes.extend(terms.iter().cloned());
            } else {
                resolved_owes.push(dep.clone());
            }
        }
        if def.needs_flow.is_some() {
            for s in &mut steps {
                if s.owes.is_empty() {
                    s.owes.extend(resolved_owes.iter().cloned());
                }
            }
        } else if let Some(only) = steps.first_mut() {
            only.owes = resolved_owes;
        }
        out.extend(steps);
    }
    out
}

pub(super) fn effective_reads(
    step: &UnfoldedStep,
    gate_scopes: &BTreeMap<String, Vec<String>>,
) -> Vec<String> {
    let mut out = step.reads.clone();
    for gate in &step.gates {
        if let Some(scopes) = gate_scopes.get(gate) {
            for pat in scopes {
                if !out.contains(pat) {
                    out.push(pat.clone());
                }
            }
        }
    }
    out
}

/// Compute what the host does at `trigger`: loads the current step's skill
/// (if not yet loaded) and evaluates gates only when [`host_gate_runs`] says
/// yes (`StepEnd` or `BeforeAct`, never `AfterEdit`).
pub fn host_plan(
    unfolded: &[UnfoldedStep],
    state: &SessionFlow,
    loaded_skills: &[String],
    trigger: GateTrigger,
) -> HostStepPlan {
    let step_ids: Vec<String> = unfolded.iter().map(|s| s.id.clone()).collect();
    let trace = trace_events(&step_ids, state);
    let current = unfolded.iter().enumerate().find(|(i, _)| {
        let idx = u32::try_from(*i).unwrap_or(u32::MAX);
        !step_stands(idx, &trace)
    });
    let Some((_, step)) = current else {
        return HostStepPlan::default();
    };
    let load_skill = step
        .skill
        .as_ref()
        .filter(|sk| !loaded_skills.iter().any(|l| l == *sk))
        .cloned();
    let run_gates = if host_gate_runs(trigger) {
        step.gates.clone()
    } else {
        Vec::new()
    };
    HostStepPlan {
        step_id: Some(step.id.clone()),
        load_skill,
        run_gates,
    }
}

fn step_query(
    unfolded: &[UnfoldedStep],
    target_step: &str,
    state: &SessionFlow,
) -> Option<(u32, Vec<StepEdge>, Vec<writfold_core::followed::StepEvent>)> {
    let step_ids: Vec<String> = unfolded.iter().map(|s| s.id.clone()).collect();
    let trace = trace_events(&step_ids, state);
    let target_idx = u32::try_from(unfolded.iter().position(|s| s.id == target_step)?).ok()?;
    let empty_scopes = BTreeMap::new();
    let edges: Vec<StepEdge> = build_edges(unfolded, &empty_scopes)
        .into_iter()
        .map(|(e, _, _)| e)
        .collect();
    Some((target_idx, edges, trace))
}

/// Name the direct unmet dependency of `target_step` via [`first_unmet_dep`].
pub fn direct_blocker(
    unfolded: &[UnfoldedStep],
    target_step: &str,
    state: &SessionFlow,
) -> Option<String> {
    let (target_idx, edges, trace) = step_query(unfolded, target_step, state)?;
    let blocker = first_unmet_dep(target_idx, &edges, &trace)?;
    unfolded.get(blocker as usize).map(|s| s.id.clone())
}

/// Name the next step a refusal of `target_step` should advise via
/// [`next_allowed_step`], guaranteeing the named step is itself allowed.
pub fn refusal_next_step(
    unfolded: &[UnfoldedStep],
    target_step: &str,
    state: &SessionFlow,
) -> Option<String> {
    let (target_idx, edges, trace) = step_query(unfolded, target_step, state)?;
    let fuel = u32::try_from(unfolded.len()).unwrap_or(u32::MAX);
    let next_idx = next_allowed_step(target_idx, &edges, &trace, fuel)?;
    unfolded.get(next_idx as usize).map(|s| s.id.clone())
}

/// Record `"moved"` events for every unfolded step whose subject (`reads` or
/// gate `scope`) covers `rel_path` (#1886).
pub fn record_write_moves(
    ws: &Workspace,
    session: &str,
    unfolded: &[UnfoldedStep],
    gate_scopes: &BTreeMap<String, Vec<String>>,
    rel_path: &str,
) -> Result<Vec<String>, String> {
    let mut reopened = Vec::new();
    for step in unfolded {
        let reads = effective_reads(step, gate_scopes);
        if reads.is_empty() {
            continue;
        }
        let pats: Vec<&str> = reads.iter().map(String::as_str).collect();
        if in_scope(&pats, rel_path) {
            record_step(ws, session, &step.id, "moved")?;
            reopened.push(step.id.clone());
        }
    }
    Ok(reopened)
}
