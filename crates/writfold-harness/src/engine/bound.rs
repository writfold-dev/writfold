//! A bound shown beforehand for a child agent or a plan step (#1747):
//! what it may read, change, run, and send, and how much (requests/calls).
//!
//! Once the operator approves the bound once, operations within that bound
//! execute without asking again in the middle (`within_never_refused`).
//! Any operation outside the approved bound is refused immediately, names the
//! bound clearly, and asks nobody (`within_sound`, `scope_narrows`).
use super::{Engine, spawn_args};
use crate::detail::Detail;
use crate::id::AgentId;
use crate::profile::{ALL_ACTS, Profile, act_label, child_asks, meet_acts};
use crate::tool::{Call, Kind};
use crate::wants::{Act, At, Want};
use writfold_core::native::authority::{self, Effect, Far, Name, Said, Scope, Word};

#[cfg(test)]
mod tests;

/// A scope approved beforehand for a child or plan step (#1747).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Bound {
    /// Human-readable name (e.g. `"child bound (fixer)"` or `"plan step bound (implement)"`).
    pub label: String,
    /// Explicit tool names allowed when narrowed by a tool list (empty means any tool matching `acts`).
    pub tools: Vec<String>,
    /// Canonical acts permitted inside this bound.
    pub acts: Vec<Act>,
    /// Summary of what may be read.
    pub read: String,
    /// Summary of what may be changed.
    pub change: String,
    /// Summary of what may be run.
    pub run: String,
    /// Summary of what may be sent.
    pub send: String,
    /// Maximum model requests granted (when bounded).
    pub requests: Option<u64>,
    /// Maximum tool calls permitted (when bounded).
    pub max_calls: Option<u64>,
    /// Tool calls dispatched so far under this bound.
    pub calls_used: u64,
    /// True once approved beforehand by the operator (or opened in `open` mode).
    pub approved: bool,
}

impl Bound {
    /// One-line summary showing read, change, run, send, and budget.
    pub fn summary(&self) -> String {
        let budget = match (self.requests, self.max_calls) {
            (Some(r), Some(c)) => format!("{r} requests, {c} calls"),
            (Some(r), None) => format!("{r} requests"),
            (None, Some(c)) => format!("{c} calls"),
            (None, None) => "session allowance".to_owned(),
        };
        format!(
            "{}: read={}; change={}; run={}; send={}; budget={budget}",
            self.label, self.read, self.change, self.run, self.send
        )
    }

    /// Whether `tool` is allowed by an explicit tool list (when non-empty).
    pub fn tool_allowed(&self, tool: &str) -> bool {
        if self.tools.is_empty() {
            return true;
        }
        self.tools.iter().any(|t| tool_matches(t, tool))
    }
}

fn tool_matches(declared: &str, tool: &str) -> bool {
    let norm = declared.rsplit('.').next().unwrap_or(declared);
    norm == tool
        || (norm == "write" && tool == "edit")
        || (norm == "shell" && matches!(tool, "run" | "task"))
        || (norm == "network" && matches!(tool, "web" | "run"))
        || (norm == "mail" && matches!(tool, "mail" | "send"))
}

/// Map a tool or effect name (from `spawn` `tools` or a plan step's `tools=...`)
/// to the acts it grants.
pub fn acts_for_tools(tools: &[String]) -> Vec<Act> {
    let mut acts = Vec::new();
    for raw in tools {
        let name = raw.rsplit('.').next().unwrap_or(raw.as_str());
        let mapped: &[Act] = match name {
            "read" | "search" | "compose" => &[Act::Read],
            "edit" | "write" | "adopt" | "merge" => &[Act::Write],
            "run" | "shell" | "task" => &[Act::Run],
            "kb" => &[Act::Kb],
            "gate" => &[Act::Gate],
            "plan" => &[Act::Plan],
            "skill" => &[Act::Skill],
            "commit" | "forward" | "worktree" => &[Act::Commit],
            "deliver" => &[Act::Deliver],
            "publish" | "push" => &[Act::Publish, Act::Push],
            "web" => &[Act::Fetch],
            "network" => &[Act::Reach, Act::Fetch],
            "spawn" | "wait" | "stop" | "hand_over" => &[Act::Spawn],
            "mail" | "send" => &[Act::Mail],
            "ask" => &[Act::Ask],
            "report" => &[Act::Report],
            _ => &[],
        };
        for act in mapped {
            if !acts.contains(act) {
                acts.push(*act);
            }
        }
    }
    ALL_ACTS
        .into_iter()
        .filter(|act| acts.contains(act))
        .collect()
}

fn describe_categories(acts: &[Act], own_tree: bool) -> (String, String, String, String) {
    let read = if acts.contains(&Act::Read) {
        "work tree".to_owned()
    } else {
        "nothing".to_owned()
    };
    let mut changes = Vec::new();
    if acts.contains(&Act::Write) {
        changes.push(if own_tree {
            "own tree"
        } else {
            "shared work tree"
        });
    }
    if acts.contains(&Act::Commit) {
        changes.push("local commits");
    }
    if acts.contains(&Act::Kb) || acts.contains(&Act::Plan) || acts.contains(&Act::Gate) {
        changes.push("KB records");
    }
    let change = if changes.is_empty() {
        "nothing".to_owned()
    } else {
        changes.join(", ")
    };
    let run = if acts.contains(&Act::Run) {
        "contained commands".to_owned()
    } else {
        "nothing".to_owned()
    };
    let mut sends = Vec::new();
    if acts.contains(&Act::Mail) {
        sends.push("mail");
    }
    if acts.contains(&Act::Reach) {
        sends.push("network");
    }
    if acts.contains(&Act::Fetch) {
        sends.push("web");
    }
    if acts.contains(&Act::Publish) || acts.contains(&Act::Push) || acts.contains(&Act::Deliver) {
        sends.push("publish");
    }
    if acts.contains(&Act::Ask) {
        sends.push("ask");
    }
    let send = if sends.is_empty() {
        "nothing".to_owned()
    } else {
        sends.join(", ")
    };
    (read, change, run, send)
}

/// Build a bound for a plan step that names its tools (#1747).
pub fn for_plan_step(
    step_id: &str,
    tools: &[String],
    requests: Option<u64>,
    max_calls: Option<u64>,
) -> Bound {
    let acts = acts_for_tools(tools);
    let (read, change, run, send) = describe_categories(&acts, false);
    Bound {
        label: format!("plan step bound ({step_id})"),
        tools: tools.to_vec(),
        acts,
        read,
        change,
        run,
        send,
        requests,
        max_calls,
        calls_used: 0,
        approved: false,
    }
}

/// Whether `spawn` options request a pre-approved bound beforehand (#1747).
pub(crate) fn requests_bound(options: &spawn_args::Options) -> bool {
    options.bound
        || !options.tools.is_empty()
        || options.max_calls.is_some()
        || options.step.is_some()
}

/// Build the complete bound a `spawn` call would run its child under (#1747).
pub(crate) fn for_spawn(
    engine: &Engine,
    call: &Call,
    options: &spawn_args::Options,
    profile: Option<&Profile>,
    requests_budget: Option<u64>,
) -> Bound {
    let parent_held = engine
        .agents
        .get(&call.agent)
        .map(super::Agent::held_acts)
        .unwrap_or_default();
    let own_tree = options.own || profile.is_some_and(|p| p.own);
    let wants_write =
        options.write || own_tree || profile.is_some_and(|p| p.asks.contains(&Act::Write));
    let mut acts = if !options.tools.is_empty() {
        meet_acts(&acts_for_tools(&options.tools), &parent_held)
    } else if let Some(prof) = profile {
        meet_acts(&prof.asks, &parent_held)
    } else {
        let mut base = child_asks();
        if !wants_write {
            base.retain(|a| *a != Act::Write);
        }
        meet_acts(&base, &parent_held)
    };
    if !wants_write {
        acts.retain(|a| *a != Act::Write);
    }
    let label = match options.step.as_deref() {
        Some(step) => format!("plan step bound ({step})"),
        None => format!("child bound ({})", call.subject),
    };
    let (read, change, run, send) = describe_categories(&acts, own_tree);
    let requests = requests_budget
        .or(options.requests)
        .or_else(|| profile.and_then(|p| p.fuel))
        .or(Some(engine.limits.child_fuel));
    Bound {
        label,
        tools: options.tools.clone(),
        acts,
        read,
        change,
        run,
        send,
        requests,
        max_calls: options.max_calls,
        calls_used: 0,
        approved: false,
    }
}

/// Effect carried by a `spawn` call that requests a bound beforehand.
pub(crate) fn spawn_bound_wants(call: &Call) -> Option<Want> {
    if call.kind != Kind::Spawn {
        return None;
    }
    let options = spawn_args::options(&call.args);
    requests_bound(&options).then(|| Want::new(Act::Spawn, At::Beyond, vec!["bound".into()]))
}

/// Push `Word::Ask` for a `spawn` call requesting a bound beforehand (#1747).
pub(crate) fn push_bound_said(engine: &Engine, call: &Call, said: &mut Vec<Said>) {
    if call.kind != Kind::Spawn {
        return;
    }
    let options = spawn_args::options(&call.args);
    if !requests_bound(&options) {
        return;
    }
    let scope = Scope {
        act: Some(Act::Spawn),
        lo: Far::Beyond,
        hi: Far::Beyond,
        name: Name::Under(engine.names.numbers(&["bound".to_owned()])),
        call: None,
    };
    said.push(authority::own_file(Word::Ask, scope));
}

/// Populate the permission box for `spawn` with the child's complete bound (#1747).
pub(crate) fn fill_spawn_detail(engine: &Engine, call: &Call, detail: &mut Detail) {
    if call.kind != Kind::Spawn {
        return;
    }
    let options = spawn_args::options(&call.args);
    let profile = engine.profiles.get(&call.subject);
    let b = for_spawn(engine, call, &options, profile, None);
    if detail.does.is_empty() && requests_bound(&options) {
        detail.does = format!("start {} under {}", call.subject, b.label);
    }
    if detail.without.is_empty() && requests_bound(&options) {
        detail.without = format!("{} is not started", call.subject);
    }
    detail.asks.push(format!("bound: {}", b.summary()));
    if requests_bound(&options) {
        detail.asks.push(
            "approved once: calls inside this bound run without asking again; anything outside is refused naming the bound"
                .to_owned(),
        );
    }
}

/// Narrow `held` and `askable` when a spawn requests a pre-approved bound (#1747).
pub(crate) fn narrow_for_bound(
    options: &spawn_args::Options,
    held: &mut Vec<Act>,
    askable: &mut Vec<Act>,
) {
    if !requests_bound(options) {
        return;
    }
    if !options.tools.is_empty() {
        *held = meet_acts(held, &acts_for_tools(&options.tools));
    }
    askable.clear();
}

/// Install an approved bound on a newly spawned child (#1747), returning the
/// parent note with the bound line appended when installed.
pub(crate) fn install_child_bound(
    engine: &mut Engine,
    child: AgentId,
    call: &Call,
    options: &spawn_args::Options,
    profile: Option<&Profile>,
    kid_fuel: u64,
    given: String,
) -> String {
    if !requests_bound(options) {
        return given;
    }
    let mut b = for_spawn(engine, call, options, profile, Some(kid_fuel));
    b.approved = true;
    let line = format!("approved {}", b.summary());
    engine.limits.bounds.insert(child, b);
    format!("{given}\n{line}")
}

/// Attach an operator-approved plan-step bound to `agent` (e.g. `AgentId::MAIN`, #1747).
pub fn approve_plan_step(engine: &mut Engine, agent: AgentId, mut bound: Bound) {
    bound.approved = true;
    engine.limits.bounds.insert(agent, bound);
}

/// Remove any active approved bound from `agent`.
pub fn clear_bound(engine: &mut Engine, agent: AgentId) {
    engine.limits.bounds.remove(&agent);
}

/// Inspect the active approved bound for `agent`, if any.
pub fn active_bound(engine: &Engine, agent: AgentId) -> Option<&Bound> {
    engine.limits.bounds.get(&agent).filter(|b| b.approved)
}

/// If `agent` runs under an approved bound and `call` falls outside it,
/// return a refusal message naming the bound (`within_sound`, #1747).
pub(crate) fn outside_reason(engine: &Engine, call: &Call, musts: &[Want]) -> Option<String> {
    let b = active_bound(engine, call.agent)?;
    if let Some(cap) = b.max_calls
        && b.calls_used >= cap
    {
        return Some(format!(
            "refused: outside {} — call budget of {cap} exhausted ({})",
            b.label,
            b.summary()
        ));
    }
    if !b.tool_allowed(&call.tool) {
        return Some(format!(
            "refused: outside {} — tool `{}` is not permitted ({})",
            b.label,
            call.tool,
            b.summary()
        ));
    }
    for want in musts {
        if !b.acts.contains(&want.act) {
            let name = act_label(want.act).1;
            return Some(format!(
                "refused: outside {} — {name} is not permitted ({})",
                b.label,
                b.summary()
            ));
        }
        let leaves_tree = matches!(want.act, Act::Read | Act::Write | Act::Run)
            && matches!(want.at, At::Beyond | At::Guarded);
        if leaves_tree {
            return Some(format!(
                "refused: outside {} — reaching beyond the work tree is not permitted ({})",
                b.label,
                b.summary()
            ));
        }
    }
    None
}

/// Effects of `call` covered by `agent`'s approved bound (`within_never_refused`, #1747):
/// injected as `authority::answer` so calls inside the bound run without asking again.
pub(crate) fn covered_by_bound(engine: &Engine, call: &Call) -> Vec<Effect> {
    if active_bound(engine, call.agent).is_none() {
        return Vec::new();
    }
    // An explicit Core guard rule asking about this call still stands.
    if engine.record(call).is_some_and(|held| held.ruled) {
        return Vec::new();
    }
    let Ok(wants) = engine.wants(call) else {
        return Vec::new();
    };
    let musts = engine.musts(call, &wants);
    if outside_reason(engine, call, &musts).is_some() {
        return Vec::new();
    }
    musts
        .iter()
        .map(|want| want.effect(&engine.names, call.id.0))
        .collect()
}

/// Count one dispatched call against `agent`'s active approved bound.
pub(crate) fn note_dispatched(engine: &mut Engine, agent: AgentId) {
    if let Some(b) = engine.limits.bounds.get_mut(&agent)
        && b.approved
    {
        b.calls_used = b.calls_used.saturating_add(1);
    }
}
