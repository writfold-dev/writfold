//! Which model and effort an agent's requests name (#973, #975): the
//! session's choice, except for a child, which keeps what was chosen for it
//! at its start.
use super::OpenAi;
use crate::providers;
use writfold_harness::{event::ModelChoice, id::AgentId};

impl OpenAi {
    /// The `prompt_cache_key` of `agent`'s requests, when they carry one: a
    /// digest of the session's ID and the agent's number, so it names
    /// neither, and a child has its own (#990).
    pub(super) fn cache_key(&self, agent: AgentId) -> Option<String> {
        let session = self.session.as_ref().filter(|_| self.keyed)?;
        let digest = crate::digest::of_text(&format!("prompt-cache\0{session}\0{}", agent.0));
        Some(
            digest
                .trim_start_matches("sha256:")
                .chars()
                .take(32)
                .collect(),
        )
    }

    /// The main agent's choice from its next request, or a child's from its
    /// start, which it keeps.
    pub(super) fn keep(&mut self, agent: AgentId, choice: &ModelChoice) {
        if agent == AgentId::MAIN {
            self.model = providers::wire(&choice.id);
            self.effort = choice.effort.clone();
        } else {
            let mut choice = choice.clone();
            choice.id = providers::wire(&choice.id);
            self.children.insert(agent, choice);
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
