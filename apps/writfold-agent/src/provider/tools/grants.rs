//! Per-agent tool filtering by grants (#1066): follows `native::grants::within`
//! and `tools::effects` so children are never offered tools their grants refuse.
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use writfold_core::native::authority::Act;
use writfold_harness::id::AgentId;

/// What a session's list of tools holds.
pub(in crate::provider) struct Listing {
    /// Tools the session does not offer (#892).
    pub withheld: Vec<String>,
    /// What a turn may spend, as `spawn` says it (#1581).
    pub allowance: u64,
    /// Set while the session holds a goal (#1600).
    pub goal: Arc<AtomicBool>,
    /// Set when `[tasks] on = true` (#989); false leaves tool list byte-equal.
    pub tasks: bool,
    /// Per-agent acts held or askable (#1066); absent keeps the full list.
    pub grants: BTreeMap<AgentId, Vec<Act>>,
}

impl Default for Listing {
    fn default() -> Self {
        Listing {
            withheld: Vec::new(),
            allowance: writfold_harness::engine::ROOT_FUEL,
            goal: Arc::default(),
            tasks: false,
            grants: BTreeMap::new(),
        }
    }
}

/// Whether `name` is allowed under `acts` (matching `native::grants::within`
/// and `tools::effects`; the grant kernel remains authoritative, #1066).
fn offered_under(name: &str, acts: &[Act]) -> bool {
    let has = |act: Act| acts.contains(&act);
    match name {
        "read" | "search" => has(Act::Read),
        "web" => has(Act::Fetch),
        "edit" => has(Act::Write),
        "worktree" | "adopt" => has(Act::Write) && has(Act::Spawn),
        "run" | "task" => has(Act::Run),
        "kb" => has(Act::Kb) || has(Act::Gate) || has(Act::Plan),
        "skill" => has(Act::Skill),
        "deliver" => has(Act::Deliver),
        "publish" | "push" => has(Act::Publish) || has(Act::Push),
        "commit" | "forward" | "merge" => has(Act::Commit),
        "ask" => has(Act::Ask),
        "spawn" | "wait" | "stop" | "hand_over" => has(Act::Spawn),
        "mail" => has(Act::Mail),
        "report" => has(Act::Report),
        "compose" => has(Act::Ask) && has(Act::Read),
        _ => true,
    }
}

impl Listing {
    /// The list `agent`'s request carries: the main agent's `ask` can claim
    /// the goal while one is open; when `[tasks] on = true`, `task` and
    /// `run`'s `background`/`wake` are added (#989). Children only receive
    /// definitions for tools permitted by their grants (#1066).
    /// `grouped`: as the route of a ChatGPT plan takes them.
    pub fn offered(&self, agent: AgentId, grouped: bool) -> Vec<Value> {
        let mut list = super::declared_for(self.allowance);
        if self.tasks {
            super::tasks::attach(&mut list);
        }
        list.retain(|one| !(self.withheld.iter()).any(|name| one["name"] == name.as_str()));
        if let Some(acts) = self.grants.get(&agent) {
            list.retain(|one| one["name"].as_str().is_none_or(|n| offered_under(n, acts)));
        }
        let claims = agent == AgentId::MAIN && self.goal.load(Ordering::SeqCst);
        if let Some(ask) = list.iter_mut().find(|one| claims && one["name"] == "ask") {
            super::ask::claimable(ask);
        }
        if grouped {
            return crate::provider::plan::tools(list);
        }
        list
    }
}
