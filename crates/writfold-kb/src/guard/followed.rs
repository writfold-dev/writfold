//! Followed flows runtime in Core (#1883):
//!
//! - Ways into a flow: Named (`/flow`), OpenRun, Matched (declared words, no
//!   model call, shown to operator and left with `none` / `flow: none`),
//!   Effect (guarded read/write path matching a flow), or explicit `flow: none`.
//! - Leaving a flow is enforced by the proved [`change_flow`] kernel: the
//!   model may enter a flow and may NEVER leave it; only the operator leaves.
//! - Derived pipeline, monotone admission, and end-of-run account live in
//!   [`super::followed_view`] and are re-exported here.
use super::flow::Flow;
use super::flow_text;
pub use super::followed_view::{
    DerivedStep, admit, derive_steps, end_account, flow_steps, format_pipeline, record_similar,
    record_step, status_line, trace_events,
};
use crate::workspace::Workspace;
use serde_json::{Value, json};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use writfold_core::followed::{Actor, Entry, Transition, change_flow, entry_way};

/// Directory under `<KB git dir>/writfold/` storing per-session flow state.
pub const DIR: &str = "flows";
/// Schema of the local session flow state file.
pub const SCHEMA: &str = "writfold-session-flow/1";

/// Persisted session flow binding (NEVER stores a step cursor!).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SessionFlow {
    pub schema: String,
    pub session: String,
    pub active_flow: Option<String>,
    pub entry: String,
    pub explicit_none: bool,
    pub matched_word: Option<String>,
    pub similar_notes: Vec<String>,
    pub waived: Vec<String>,
    /// Recorded step witnesses `(step_id, kind)` for derived trace replay.
    pub step_events: Vec<RecordedStep>,
}

/// One recorded step event in the flow trace (oldest-first on disk; reversed
/// to newest-first for the kernel).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordedStep {
    pub step: String,
    /// `"did"`, `"moved"`, or `"cut"`.
    pub kind: String,
}

/// Outcome of resolving a prompt against declared flows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PromptResult {
    pub flow: Option<String>,
    pub entry: Entry,
    pub status_line: String,
    pub notice: String,
}

pub fn entry_name(e: Entry) -> &'static str {
    match e {
        Entry::Named => "named",
        Entry::Matched => "matched",
        Entry::Effect => "effect",
        Entry::OpenRun => "open-run",
        Entry::None => "none",
    }
}

pub fn state_path(ws: &Workspace, session: &str) -> Option<PathBuf> {
    let id = crate::workspace::seat::session_id(Some(session))?;
    let repo = ws.repo.as_ref()?;
    Some(
        repo.git_dir
            .join("writfold")
            .join(DIR)
            .join(format!("{id}.json")),
    )
}

fn str_list(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn decode_state(text: &str) -> Option<SessionFlow> {
    let v: Value = serde_json::from_str(text).ok()?;
    let schema = v["schema"].as_str()?.to_owned();
    let step_events = v["step_events"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    Some(RecordedStep {
                        step: x["step"].as_str()?.to_owned(),
                        kind: x["kind"].as_str()?.to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(SessionFlow {
        schema,
        session: v["session"].as_str().unwrap_or("").to_owned(),
        active_flow: v["active_flow"].as_str().map(str::to_owned),
        entry: v["entry"].as_str().unwrap_or("none").to_owned(),
        explicit_none: v["explicit_none"].as_bool().unwrap_or(false),
        matched_word: v["matched_word"].as_str().map(str::to_owned),
        similar_notes: str_list(&v["similar_notes"]),
        waived: str_list(&v["waived"]),
        step_events,
    })
}

fn encode_state(s: &SessionFlow) -> Value {
    let events: Vec<Value> = s
        .step_events
        .iter()
        .map(|e| json!({"step": e.step, "kind": e.kind}))
        .collect();
    json!({
        "schema": s.schema,
        "session": s.session,
        "active_flow": s.active_flow,
        "entry": s.entry,
        "explicit_none": s.explicit_none,
        "matched_word": s.matched_word,
        "similar_notes": s.similar_notes,
        "waived": s.waived,
        "step_events": events,
    })
}

pub fn load(ws: &Workspace, session: &str) -> SessionFlow {
    let loaded = state_path(ws, session)
        .and_then(|p| crate::files::text(p).ok())
        .and_then(|t| decode_state(&t))
        .filter(|s| s.schema == SCHEMA);
    loaded.unwrap_or_else(|| SessionFlow {
        schema: SCHEMA.to_owned(),
        session: session.to_owned(),
        ..SessionFlow::default()
    })
}

pub fn save(ws: &Workspace, state: &SessionFlow) -> Result<(), String> {
    let Some(path) = state_path(ws, &state.session) else {
        return Err("flow state needs a KB under Git and a valid session ID".into());
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create flow state dir {}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(&encode_state(state))
        .map_err(|e| format!("cannot encode flow state: {e}"))?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| format!("cannot write flow state {}: {e}", path.display()))?;
    std::io::Write::write_all(&mut file, format!("{text}\n").as_bytes())
        .map_err(|e| format!("cannot write flow state {}: {e}", path.display()))
}

/// Find a declared flow matching a leading `/<id>` slash prefix.
pub fn match_named<'a>(flows: &'a [Flow], prompt: &str) -> Option<&'a Flow> {
    let first = prompt.split_whitespace().next()?;
    let id = first.strip_prefix('/')?;
    flows.iter().find(|f| f.id == id)
}

/// Match declared words in `prompt` without any model call (case-insensitive
/// token match).
pub fn match_words<'a>(flows: &'a [Flow], prompt: &str) -> Option<(&'a Flow, String)> {
    let tokens: Vec<String> = prompt
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
        .filter(|t| !t.is_empty())
        .map(|t| t.to_ascii_lowercase())
        .collect();
    for flow in flows {
        for word in &flow.words {
            let needle = word.trim().to_ascii_lowercase();
            if !needle.is_empty() && tokens.iter().any(|t| t == &needle) {
                return Some((flow, word.clone()));
            }
        }
    }
    None
}

/// Match a flow by a guarded read/write path effect.
pub fn match_effect<'a>(flows: &'a [Flow], rel_path: &str) -> Option<&'a Flow> {
    for flow in flows {
        for row in &flow.rows {
            if row.before && !row.rule.paths.is_empty() {
                let pats: Vec<&str> = row.rule.paths.iter().map(String::as_str).collect();
                if writfold_core::scope::in_scope(&pats, rel_path) {
                    return Some(flow);
                }
            }
        }
    }
    None
}

/// Whether `prompt` is an explicit operator request for `flow: none` (or one
/// word `none` leaving a matched flow).
pub fn is_explicit_none(prompt: &str, was_matched: bool) -> bool {
    let t = prompt.trim().to_ascii_lowercase();
    t == "flow: none"
        || t.starts_with("flow: none ")
        || t == "/flow none"
        || (was_matched && (t == "none" || t == "leave"))
}

/// Apply an actor's request to enter or leave a flow, enforced by the proved
/// [`change_flow`] kernel.
pub fn transition(
    ws: &Workspace,
    session: &str,
    want_flow: Option<&str>,
    entry: Entry,
    actor: Actor,
) -> Result<Transition, String> {
    let mut state = load(ws, session);
    let active = state.active_flow.is_some();
    let want_active = want_flow.is_some();
    let tr = change_flow(active, want_active, actor);
    match tr {
        Transition::Enter => {
            state.active_flow = want_flow.map(str::to_owned);
            state.entry = entry_name(entry).to_owned();
            state.explicit_none = false;
            let _ = save(ws, &state);
            Ok(Transition::Enter)
        }
        Transition::Leave => {
            state.active_flow = None;
            state.entry = entry_name(Entry::None).to_owned();
            state.explicit_none = true;
            state.matched_word = None;
            let _ = save(ws, &state);
            Ok(Transition::Leave)
        }
        Transition::Refused => Err(
            "refused: only the operator may leave an active flow (use `flow: none` as operator)"
                .into(),
        ),
        Transition::Keep => Ok(Transition::Keep),
    }
}

/// Resolve flow entry on a submitted prompt (shared by BOTH hooks and
/// native harness!). Calls the proved [`entry_way`] and [`change_flow`]
/// kernels.
pub fn on_prompt(
    ws: &Workspace,
    cwd: &Path,
    session: &str,
    prompt: &str,
    open_run_flow: Option<&str>,
    actor: Actor,
) -> Result<PromptResult, String> {
    let flows = flow_text::flows(ws, cwd);
    let mut state = load(ws, session);
    let was_matched = state.entry == "matched" && state.active_flow.is_some();
    let explicit_none = is_explicit_none(prompt, was_matched);
    if explicit_none && state.active_flow.is_some() {
        let tr = transition(ws, session, None, Entry::None, actor)?;
        if tr == Transition::Refused {
            return Err("only the operator may leave an active flow".into());
        }
        return Ok(PromptResult {
            flow: None,
            entry: Entry::None,
            status_line: "flow: none".to_owned(),
            notice: "flow: none (left by operator)".to_owned(),
        });
    }
    let named = match_named(&flows, prompt);
    let open = open_run_flow.and_then(|id| flows.iter().find(|f| f.id == id));
    let matched = match_words(&flows, prompt);
    let way = entry_way(
        explicit_none,
        named.is_some(),
        open.is_some(),
        matched.is_some(),
        false,
    );
    let chosen = match way {
        Entry::Named => named.map(|f| (f, None)),
        Entry::OpenRun => open.map(|f| (f, None)),
        Entry::Matched => matched.map(|(f, w)| (f, Some(w))),
        Entry::Effect | Entry::None => None,
    };
    if let Some((flow, word)) = chosen {
        let _ = transition(ws, session, Some(&flow.id), way, actor)?;
        state = load(ws, session);
        state.matched_word = word.clone();
        let _ = save(ws, &state);
        let pipeline = format_pipeline(flow, &state, None);
        let notice = match (way, word) {
            (Entry::Matched, Some(w)) => {
                format!(
                    "flow: {} (matched {w:?}; reply `none` or `flow: none` to leave)",
                    flow.id
                )
            }
            _ => format!("flow: {} ({})", flow.id, entry_name(way)),
        };
        return Ok(PromptResult {
            flow: Some(flow.id.clone()),
            entry: way,
            status_line: pipeline,
            notice,
        });
    }
    if let Some(active_id) = &state.active_flow
        && let Some(flow) = flows.iter().find(|f| &f.id == active_id)
    {
        return Ok(PromptResult {
            flow: Some(flow.id.clone()),
            entry: Entry::OpenRun,
            status_line: format_pipeline(flow, &state, None),
            notice: format!("flow: {}", flow.id),
        });
    }
    Ok(PromptResult {
        flow: None,
        entry: Entry::None,
        status_line: "flow: none".to_owned(),
        notice: "flow: none".to_owned(),
    })
}

/// Trigger flow entry by a guarded effect path (read/write) if no flow is
/// active yet and operator has not explicitly set `flow: none`.
pub fn on_effect(ws: &Workspace, cwd: &Path, session: &str, rel_path: &str) -> Option<String> {
    let state = load(ws, session);
    if state.active_flow.is_some() {
        return state.active_flow;
    }
    let flows = flow_text::flows(ws, cwd);
    let hit = match_effect(&flows, rel_path)?;
    let way = entry_way(state.explicit_none, false, false, false, true);
    if way == Entry::Effect
        && transition(ws, session, Some(&hit.id), Entry::Effect, Actor::Host).is_ok()
    {
        return Some(hit.id.clone());
    }
    None
}
