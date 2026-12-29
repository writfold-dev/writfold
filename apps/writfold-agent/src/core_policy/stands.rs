//! The pin, the time and where the session stands, for its journal (#849).
use super::{CorePolicy, refusal};
use writfold_core::{
    guard::{Decision, Fact, combine},
    native::policy::judge,
    site::{Basis, Posture},
};
use writfold_harness::{id::AgentId, site::Verdict, tool::Call};
use writfold_kb::guard::site as guard_site;

impl CorePolicy {
    /// The pin as it is now; a refusal naming the change when it moved.
    pub(super) fn pinned(&self) -> Result<(), Verdict> {
        let checked = self.pin.check();
        if judge(checked.fact, Posture::Deny, Basis::NoRules) == Decision::Pass {
            return Ok(());
        }
        let why = checked.why.unwrap_or_else(|| "it could not be read".into());
        Err(Verdict::deny(
            &format!("the policy pinned at session start no longer holds: {why}; dispatch stops"),
            "a person reviews the policy change, then starts a new session to pin it",
        ))
    }

    /// What the stop rules find unmet of `agent` now, as the stop site
    /// would say it (its next step), read only: no block is spent, no draft
    /// written. None when it cannot be read.
    pub(super) fn owed(&self, agent: AgentId) -> Option<Option<String>> {
        self.pinned().ok()?;
        let id = format!("agent-{}", agent.0);
        let child = (agent.0 != 0).then(|| {
            let kind = self.children.get(&agent.0).map_or("", String::as_str);
            (id.as_str(), kind)
        });
        let unmet = writfold_kb::guard::stop_owes_by(&self.ws, &self.cwd, self.now(), child);
        Some(unmet.map(|reason| {
            refusal::said_next(&reason).unwrap_or_else(|| refusal::enforced(&reason))
        }))
    }

    /// Whether the guard rule that asked about `call` is now met, read
    /// only: no refusal count bumped, no shell snapshot written (#1702).
    pub(super) fn call_met(&self, agent: AgentId, call: &Call) -> Option<bool> {
        self.pinned().ok()?;
        let event = crate::site_event::of(self, agent.0, call, None);
        let input = event.canonical();
        let cwd = self.cwd_of(agent.0);
        let places = (cwd.as_path(), self.home.as_deref());
        let sited = guard_site::decide(&self.ws, &input, places, self.now(), Posture::Deny);
        let decided = combine(sited.decision, judge(Fact::Met, sited.posture, sited.basis));
        Some(decided == Decision::Pass)
    }

    pub(crate) fn now(&self) -> i64 {
        self.clock.unwrap_or_else(writfold_kb::time::now)
    }

    /// The digest of the policy this session is pinned to; none when no
    /// file declares one.
    pub(crate) fn pin_digest(&self) -> Option<String> {
        (self.pin.len() > 0).then(|| self.pin.digest())
    }

    /// The delivery modes the KB declares.
    pub(crate) fn modes(&self) -> Vec<String> {
        super::bind_site::mode_names(&self.ws.root)
    }

    /// Where the session stands now (#849).
    pub(crate) fn stands(&self) -> crate::journal::Stood {
        let (head, branch) = crate::start::head(&self.cwd);
        crate::journal::Stood {
            tree: crate::sessions::tree_of(&self.cwd),
            run: self.run.clone().unwrap_or_default(),
            head,
            branch,
            policy: self.pin.digest(),
        }
    }
}
