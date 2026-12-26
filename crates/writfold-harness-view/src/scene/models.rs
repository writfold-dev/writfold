//! The models the agents run on (#976): which one each is on, the rows that
//! say so, and what was used on each.
use super::{BlockKind, Scene, block};
use writfold_harness::{
    children::Source,
    event::{ModelChoice, Spent},
    id::AgentId,
};

/// `after` less `before`: what one report added.
fn added(after: Spent, before: Spent) -> Spent {
    let less = |after: Option<u64>, before: Option<u64>| {
        after.map(|count| count.saturating_sub(before.unwrap_or(0)))
    };
    let mut one = Spent {
        requests: after.requests.saturating_sub(before.requests),
        answered: after.answered.saturating_sub(before.answered),
        failed: after.failed.saturating_sub(before.failed),
        ..Spent::default()
    };
    one.used.total = less(after.used.total, before.used.total);
    one.used.input = less(after.used.input, before.used.input);
    one.used.cached = less(after.used.cached, before.used.cached);
    one.used.output = less(after.used.output, before.used.output);
    one
}

impl Scene {
    /// `agent`'s requests name `choice` from here on. A child's first row
    /// says so.
    pub(super) fn agent_model(&mut self, agent: AgentId, choice: &ModelChoice, source: Source) {
        self.models.insert(agent, (choice.clone(), source));
        if agent == AgentId::MAIN {
            return;
        }
        let from = match source {
            Source::Spawn => "the spawn",
            Source::Profile => "its profile",
            Source::Session => "the session",
        };
        let effort = choice.effort.as_deref().unwrap_or("default");
        let text = format!("model {} · effort {effort} · from {from}", choice.id);
        let text = crate::decide::escape(&text);
        self.push(block(agent, BlockKind::Notice, text, false));
    }

    /// The main agent's model as it stands.
    pub fn main_model(&self) -> Option<&ModelChoice> {
        let told = self.models.get(&AgentId::MAIN).map(|(choice, _)| choice);
        self.model.as_ref().or(told)
    }

    /// The model `agent`'s requests name, when the session said.
    pub fn model_of(&self, agent: AgentId) -> Option<&ModelChoice> {
        match agent {
            AgentId::MAIN => self.main_model(),
            _ => self.models.get(&agent).map(|(choice, _)| choice),
        }
    }

    /// The model of a child that is not on the main agent's model and
    /// effort.
    pub(crate) fn other_model(&self, agent: AgentId) -> Option<&ModelChoice> {
        let (choice, _) = self.models.get(&agent)?;
        let main = self.main_model()?;
        (agent != AgentId::MAIN && choice != main).then_some(choice)
    }

    /// The model of the main agent's last request.
    pub(crate) fn main_ran(&self) -> Option<&ModelChoice> {
        self.main_ran.as_ref()
    }

    /// Count what a report added on the model the request named.
    pub(super) fn count_on_model(&mut self, agent: AgentId, now: Spent, before: Spent) {
        let Some((choice, _)) = self.models.get(&agent).or(self.models.get(&AgentId::MAIN)) else {
            return;
        };
        let choice = choice.clone();
        let one = added(now, before);
        if agent == AgentId::MAIN && one.requests > 0 {
            self.main_ran = Some(choice.clone());
        }
        let sum = self.by_model.entry(choice.id.clone()).or_default();
        sum.requests = sum.requests.saturating_add(one.requests);
        sum.add(one.used);
    }
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod tests;
