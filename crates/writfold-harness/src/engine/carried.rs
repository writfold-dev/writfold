//! An obligation carried from an earlier turn (#916, the stop-scope RFC):
//! a stop refused only for what the agent's last turn ended owing ends the
//! turn at once. The kernel decides (`turn::carried`, `Input::StopCarried`);
//! this module keeps what the last turn owed.
use super::{Agent, Engine};
use crate::{
    event::Released,
    id::{AgentId, Consult},
    site::{Site, Verdict},
    turn::{Ended, Input},
};
use writfold_core::guard::Decision;

/// What a stop's verdict is to the turn: carried when it is refused only
/// for what the agent's last turn ended owing, by the proved kernel
/// (`turn::carried`, #916). The refusal says so, for the screen.
pub(super) fn stop_input(state: &mut Agent, wait: Consult, verdict: &mut Verdict) -> Input {
    let brought = (verdict.parts.as_ref()).map_or_else(Vec::new, |parts| parts.brought.clone());
    let known: Vec<bool> = (brought.iter())
        .map(|one| (one.as_ref()).is_some_and(|one| state.carried.contains(one)))
        .collect();
    state.brought = brought;
    if verdict.decision == Decision::Pass || !crate::turn::carried(&known) {
        return Input::StopJudged(wait, verdict.decision.word());
    }
    if let Some(parts) = verdict.parts.as_mut() {
        parts.carried = true;
    }
    Input::StopCarried(wait)
}

/// What the model is told of a refused stop.
pub(super) fn told(site: Site, verdict: &Verdict) -> Released {
    let fix = verdict.fix.as_deref().unwrap_or("nothing named");
    let text = match verdict.parts.as_ref().is_some_and(|parts| parts.carried) {
        true => format!("still owed from an earlier turn: {fix}"),
        false => format!("{}; next: {fix}", verdict.reason),
    };
    Released::Note {
        source: site.name().to_owned(),
        text,
    }
}

impl Engine {
    /// The turn ended: what it owed is what the next one may carry. Only
    /// the turn just before counts, so any other end forgets.
    pub(super) fn keep_owed(&mut self, agent: AgentId, how: Ended) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let brought = std::mem::take(&mut state.brought);
        state.carried = match how {
            Ended::Unsettled => brought.into_iter().flatten().collect(),
            Ended::Settled | Ended::Declined | Ended::Held | Ended::Interrupted => Vec::new(),
        };
    }
}
