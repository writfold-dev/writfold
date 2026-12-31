//! Guard-site integration for followed flows (#1883), `applies_to` guidelines
//! (#1885), and sealed-check write protection (#1889).
//!
//! Invoked from [`super::site::decide_staged`] so hooks (`writfold kb hook
//! pre-tool-use`) and the native harness (`CorePolicy`) execute the exact
//! same checks and produce identical verdicts.
use super::event::KIND;
use super::{flow_compose, flow_text, followed, guidelines, paths, site::Sited};
use crate::workspace::Workspace;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;
use writfold_core::guard::{Decision, combine};
use writfold_core::site::Basis;

fn is_write_call(input: &Map<String, Value>) -> bool {
    let kind = input.get(KIND).and_then(Value::as_str);
    let tool = input.get("tool_name").and_then(Value::as_str).unwrap_or("");
    kind == Some("file.write")
        || (kind.is_none() && matches!(tool, "Write" | "Edit" | "MultiEdit" | "NotebookEdit"))
}

fn is_read_call(input: &Map<String, Value>) -> bool {
    let kind = input.get(KIND).and_then(Value::as_str);
    let tool = input.get("tool_name").and_then(Value::as_str).unwrap_or("");
    kind == Some("file.read") || (kind.is_none() && tool == "Read")
}

fn target_path(input: &Map<String, Value>) -> Option<&str> {
    input
        .get("tool_input")
        .and_then(|t| t.get("file_path").or_else(|| t.get("notebook_path")))
        .and_then(Value::as_str)
}

fn deny_with(out: &mut Sited, reason: String) {
    out.decision = combine(out.decision, Decision::Deny);
    out.basis = Basis::Judged(out.decision);
    out.reasons.push(reason);
}

fn check_target(ws: &Workspace, input: &Map<String, Value>, cwd: &Path, out: &mut Sited) {
    let Some(raw) = target_path(input) else {
        return;
    };
    let abs = paths::absolute(cwd, Path::new(raw));
    let rel = paths::in_repo(&abs).unwrap_or_else(|| raw.to_owned());
    let session = input.get("session_id").and_then(Value::as_str);
    if (is_write_call(input) || is_read_call(input))
        && let Some(sid) = session
    {
        let _ = followed::on_effect(ws, cwd, sid, &rel);
    }
    if !is_write_call(input) {
        return;
    }
    if let Some(why) = crate::gate::seal::write_denied(ws, &abs) {
        deny_with(out, why);
    }
    let actor = input
        .get("agent_id")
        .and_then(Value::as_str)
        .unwrap_or("main");
    let check = guidelines::check_file(ws, cwd, session, actor, &rel);
    if !check.admitted {
        for (_, why) in check.missing {
            deny_with(out, why);
        }
    }
}

fn gate_scopes_in(ws: &Workspace, cwd: &Path) -> BTreeMap<String, Vec<String>> {
    let repo = crate::defs::files::enclosing(&ws.root, cwd);
    let (defs, _) = crate::gate::discover::all(&ws.root, repo.as_deref());
    let mut map = BTreeMap::new();
    for def in defs {
        let pats: Vec<String> = def.patterns().into_iter().map(str::to_owned).collect();
        if !pats.is_empty() {
            map.insert(def.id, pats);
        }
    }
    map
}

fn check_active_flow(ws: &Workspace, input: &Map<String, Value>, cwd: &Path, out: &mut Sited) {
    let Some(sid) = input.get("session_id").and_then(Value::as_str) else {
        return;
    };
    let state = followed::load(ws, sid);
    let Some(flow_id) = state.active_flow.as_deref() else {
        return;
    };
    let flows = flow_text::flows(ws, cwd);
    let Some(flow) = flows.iter().find(|f| f.id == flow_id) else {
        return;
    };
    let step_ids = followed::flow_steps(flow);
    if step_ids.is_empty() || state.step_events.is_empty() {
        return;
    }
    let owed: Vec<String> = step_ids
        .iter()
        .filter(|s| state.step_events.iter().any(|e| &e.step == *s))
        .cloned()
        .collect();
    let base_admit = out.decision == Decision::Pass;
    let (passed, missing) = followed::admit(base_admit, flow, &state, &owed);
    if !passed && !missing.is_empty() {
        let mut msg = format!("flow {} owes step(s): {}", flow.id, missing.join(", "));
        if let Ok(unfolded) = flow_compose::unfold(&flow.id, &flows)
            && let Some(first_missing) = missing.first()
            && let Some(next) = flow_compose::refusal_next_step(&unfolded, first_missing, &state)
        {
            msg.push_str(&format!("; next: complete step {next}"));
        }
        deny_with(out, msg);
    }
}

/// Record `"moved"` invalidations when a completed file write touches any
/// unfolded step's read/gate subject (e.g. a deliver step editing code
/// re-opens the change flow's checks, #1886).
pub(crate) fn after_write(ws: &Workspace, input: &Map<String, Value>, cwd: &Path) {
    if !is_write_call(input) {
        return;
    }
    let Some(raw) = target_path(input) else {
        return;
    };
    let Some(sid) = input.get("session_id").and_then(Value::as_str) else {
        return;
    };
    let state = followed::load(ws, sid);
    let Some(flow_id) = state.active_flow.as_deref() else {
        return;
    };
    let flows = flow_text::flows(ws, cwd);
    let Ok(unfolded) = flow_compose::unfold(flow_id, &flows) else {
        return;
    };
    let abs = paths::absolute(cwd, Path::new(raw));
    let rel = paths::in_repo(&abs).unwrap_or_else(|| raw.to_owned());
    let scopes = gate_scopes_in(ws, cwd);
    let _ = flow_compose::record_write_moves(ws, sid, &unfolded, &scopes, &rel);
}

/// Apply followed-flow, guideline `applies_to`, and sealed-check rules at
/// the guard site.
pub(crate) fn enforce(ws: &Workspace, input: &Map<String, Value>, cwd: &Path, out: &mut Sited) {
    check_target(ws, input, cwd, out);
    check_active_flow(ws, input, cwd, out);
}
