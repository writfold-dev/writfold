//! Which model and effort an agent's requests name (#973): the session's
//! choice, except for a running child, which keeps what it started with.
use super::OpenAi;
use writfold_harness::{event::ModelChoice, id::AgentId};

impl OpenAi {
    /// A child keeps the choice in force as it starts.
    pub(super) fn pin(&mut self, agent: AgentId) {
        let now = ModelChoice {
            id: self.model.clone(),
            effort: self.effort.clone(),
        };
        self.children.insert(agent, now);
    }

    /// The model and effort of `agent`'s next request.
    pub(super) fn named(&self, agent: AgentId) -> (&str, Option<&str>) {
        match self.children.get(&agent) {
            Some(choice) => (&choice.id, choice.effort.as_deref()),
            None => (&self.model, self.effort.as_deref()),
        }
    }
}
