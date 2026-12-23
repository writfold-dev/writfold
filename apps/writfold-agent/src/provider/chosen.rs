//! Which model and effort an agent's requests name (#973, #975): the
//! session's choice, except for a child, which keeps what was chosen for it
//! at its start.
use super::OpenAi;
use writfold_harness::{event::ModelChoice, id::AgentId};

impl OpenAi {
    /// The main agent's choice from its next request, or a child's from its
    /// start, which it keeps.
    pub(super) fn keep(&mut self, agent: AgentId, choice: &ModelChoice) {
        if agent == AgentId::MAIN {
            self.model = choice.id.clone();
            self.effort = choice.effort.clone();
        } else {
            self.children.insert(agent, choice.clone());
        }
    }

    /// The model and effort of `agent`'s next request.
    pub(super) fn named(&self, agent: AgentId) -> (&str, Option<&str>) {
        match self.children.get(&agent) {
            Some(choice) => (&choice.id, choice.effort.as_deref()),
            None => (&self.model, self.effort.as_deref()),
        }
    }
}
