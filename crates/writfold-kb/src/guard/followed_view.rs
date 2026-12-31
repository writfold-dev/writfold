//! Derived flow pipeline, monotone admission, and ~10-line end-of-run
//! account (#1883, #1884). Re-exported from [`super::followed`].
use super::flow::Flow;
use super::flow_text;
use super::followed::{RecordedStep, SessionFlow, load, save};
use super::{ledger, similar};
use crate::workspace::Workspace;
use std::path::Path;
use writfold_core::followed::{
    StepEvent, StepMark, admit_with_flow, all_hold, step_holds, step_mark, step_stands,
};

/// Derived status of one step in a flow pipeline.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DerivedStep {
    pub id: String,
    pub mark: StepMark,
    pub live: bool,
    pub stands: bool,
}

/// Ordered step list of a flow: explicit `steps`, else `[[step]]` IDs, else
/// row IDs in order.
pub fn flow_steps(flow: &Flow) -> Vec<String> {
    if !flow.steps.is_empty() {
        return flow.steps.clone();
    }
    if !flow.step_defs.is_empty() {
        return flow.step_defs.iter().map(|s| s.id.clone()).collect();
    }
    flow.rows.iter().map(|r| r.id.clone()).collect()
}

/// Build newest-first kernel trace events for `flow` from recorded step
/// events.
pub fn trace_events(steps: &[String], state: &SessionFlow) -> Vec<StepEvent> {
    let mut out = Vec::new();
    for ev in state.step_events.iter().rev() {
        if ev.kind == "cut" {
            out.push(StepEvent::Cut);
            continue;
        }
        let Some(idx) = steps.iter().position(|s| s == &ev.step) else {
            continue;
        };
        let num = u32::try_from(idx).unwrap_or(u32::MAX);
        match ev.kind.as_str() {
            "did" => out.push(StepEvent::Did(num)),
            "moved" => out.push(StepEvent::Moved(num)),
            _ => {}
        }
    }
    out
}

/// Derive every step's live, durable, and pipeline mark purely from the
/// trace using the proved [`step_holds`], [`step_stands`], and [`step_mark`]
/// kernels (no stored cursor!).
pub fn derive_steps(flow: &Flow, state: &SessionFlow) -> Vec<DerivedStep> {
    let steps = flow_steps(flow);
    let trace = trace_events(&steps, state);
    let mut prior_all_met = true;
    let mut out = Vec::with_capacity(steps.len());
    for (idx, id) in steps.iter().enumerate() {
        let num = u32::try_from(idx).unwrap_or(u32::MAX);
        let live = step_holds(num, &trace);
        let stands = step_stands(num, &trace);
        let mark = step_mark(num, prior_all_met, &trace);
        if mark != StepMark::Met {
            prior_all_met = false;
        }
        out.push(DerivedStep {
            id: id.clone(),
            mark,
            live,
            stands,
        });
    }
    out
}

/// Judge an effect under the active flow, guaranteeing monotone tightening
/// via the proved [`admit_with_flow`] and [`all_hold`] kernels.
pub fn admit(
    base_admit: bool,
    flow: &Flow,
    state: &SessionFlow,
    owed_steps: &[String],
) -> (bool, Vec<String>) {
    let steps = flow_steps(flow);
    let trace = trace_events(&steps, state);
    let owes: Vec<u32> = owed_steps
        .iter()
        .filter_map(|name| steps.iter().position(|s| s == name))
        .filter_map(|i| u32::try_from(i).ok())
        .collect();
    let flow_ok = all_hold(&owes, &trace);
    let passed = admit_with_flow(base_admit, &owes, &trace);
    let missing = if flow_ok {
        Vec::new()
    } else {
        owed_steps
            .iter()
            .filter(|name| {
                steps
                    .iter()
                    .position(|s| s == *name)
                    .and_then(|i| u32::try_from(i).ok())
                    .is_some_and(|n| !step_holds(n, &trace))
            })
            .cloned()
            .collect()
    };
    (passed, missing)
}

/// Record a step event (`"did"`, `"moved"`, or `"cut"`) in the session flow
/// trace so derived state updates immediately without a stored cursor.
pub fn record_step(ws: &Workspace, session: &str, step: &str, kind: &str) -> Result<(), String> {
    let mut state = load(ws, session);
    state.step_events.push(RecordedStep {
        step: step.to_owned(),
        kind: kind.to_owned(),
    });
    save(ws, &state)
}

/// Format the pipeline status line, e.g.
/// `task  ✓ research  ▸ change 2/4: tests  ○ deliver`.
pub fn format_pipeline(
    flow: &Flow,
    state: &SessionFlow,
    substep: Option<(usize, usize, &str)>,
) -> String {
    let derived = derive_steps(flow, state);
    if derived.is_empty() {
        return format!("flow: {}", flow.id);
    }
    let mut parts = vec![flow.id.clone()];
    for s in &derived {
        let glyph = match s.mark {
            StepMark::Met => "✓",
            StepMark::Current => "▸",
            StepMark::Pending => "○",
        };
        if s.mark == StepMark::Current
            && let Some((done, total, label)) = substep
        {
            parts.push(format!("{glyph} {} {done}/{total}: {label}", s.id));
        } else {
            parts.push(format!("{glyph} {}", s.id));
        }
    }
    parts.join("  ")
}

/// Active pipeline status line for the session, or `"flow: none"`.
pub fn status_line(ws: &Workspace, cwd: &Path, session: &str) -> String {
    let state = load(ws, session);
    let Some(id) = &state.active_flow else {
        return "flow: none".to_owned();
    };
    let flows = flow_text::flows(ws, cwd);
    match flows.iter().find(|f| &f.id == id) {
        Some(flow) => format_pipeline(flow, &state, None),
        None => format!("flow: {id}"),
    }
}

/// ~10-line end-of-run account summarizing flow, steps met/re-owed,
/// guidelines loaded, similar-places statements, gates, waivers, and what
/// was not mechanically checked (#1883).
pub fn end_account(ws: &Workspace, cwd: &Path, session: &str, gate_lines: &[String]) -> String {
    let state = load(ws, session);
    let flows = flow_text::flows(ws, cwd);
    let flow = state
        .active_flow
        .as_deref()
        .and_then(|id| flows.iter().find(|f| f.id == id));
    let mut lines = Vec::new();
    match flow {
        Some(f) => {
            lines.push(format!("flow: {} ({})", f.id, state.entry));
            lines.push(format!("pipeline: {}", format_pipeline(f, &state, None)));
            let derived = derive_steps(f, &state);
            let met: Vec<&str> = derived
                .iter()
                .filter(|s| s.stands)
                .map(|s| s.id.as_str())
                .collect();
            let owed: Vec<&str> = derived
                .iter()
                .filter(|s| !s.stands)
                .map(|s| s.id.as_str())
                .collect();
            lines.push(format!("steps met: {}", joined(&met, "none")));
            lines.push(format!("steps owed: {}", joined(&owed, "none")));
        }
        None => {
            lines.push("flow: none".to_owned());
            lines.push("pipeline: none".to_owned());
            lines.push("steps met: none".to_owned());
            lines.push("steps owed: none".to_owned());
        }
    }
    let loaded_skills = loaded_guidelines(ws, session);
    lines.push(format!(
        "guidelines loaded: {}",
        joined_owned(&loaded_skills, "none")
    ));
    lines.push(format!(
        "similar places: {}",
        if state.similar_notes.is_empty() {
            "none stated".into()
        } else {
            state.similar_notes.join("; ")
        }
    ));
    lines.push(format!(
        "gates: {}",
        if gate_lines.is_empty() {
            "none".into()
        } else {
            gate_lines.join("; ")
        }
    ));
    lines.push(format!("waived: {}", joined_owned(&state.waived, "none")));
    lines.push("unchecked: design fit and relevance (not answered by any mechanical gate)".into());
    lines.join("\n")
}

/// Record a verified similar-places statement onto the session flow state.
pub fn record_similar(
    ws: &Workspace,
    repo_root: &Path,
    session: &str,
    raw: &str,
) -> Result<similar::Checked, String> {
    let stmt = similar::parse(raw)?;
    let checked = similar::check(ws, repo_root, session, &stmt);
    if !checked.accepted() {
        return Err(checked.message);
    }
    let mut state = load(ws, session);
    state.similar_notes.push(checked.message.clone());
    save(ws, &state)?;
    Ok(checked)
}

fn joined(items: &[&str], empty: &str) -> String {
    if items.is_empty() {
        empty.to_owned()
    } else {
        items.join(", ")
    }
}

fn joined_owned(items: &[String], empty: &str) -> String {
    if items.is_empty() {
        empty.to_owned()
    } else {
        items.join(", ")
    }
}

fn loaded_guidelines(ws: &Workspace, session: &str) -> Vec<String> {
    let Some(path) = ledger::path(ws, session) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in ledger::read(&path).lines {
        if line.kind == Some(super::event::Kind::Skill)
            && !line.subject.is_empty()
            && !out.contains(&line.subject)
        {
            out.push(line.subject);
        }
    }
    out
}
