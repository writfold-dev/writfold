//! Which model, provider, and effort an agent's requests name (#973, #975,
//! #1124, #1125): the session's choice, except for a child, which keeps what
//! was chosen for it at its start.
use super::{Endpoint, OpenAi};
use crate::providers;
use std::collections::BTreeMap;
use writfold_harness::{event::ModelChoice, id::AgentId, names};

/// Per-agent provider and endpoint routing state for [`OpenAi`] (#1124, #1125).
pub(super) struct Routing {
    pub(super) main_provider: String,
    pub(super) children: BTreeMap<AgentId, ModelChoice>,
    pub(super) child_providers: BTreeMap<AgentId, String>,
    pub(super) extra_endpoints: BTreeMap<String, Endpoint>,
    pub(super) last_owner: BTreeMap<AgentId, String>,
}

impl Routing {
    pub(super) fn new() -> Self {
        Routing {
            main_provider: providers::OPENAI.id.to_owned(),
            children: BTreeMap::new(),
            child_providers: BTreeMap::new(),
            extra_endpoints: BTreeMap::new(),
            last_owner: BTreeMap::new(),
        }
    }
}

impl OpenAi {
    /// The main agent's choice from its next request, or a child's from its
    /// start, which it keeps.
    pub(super) fn keep(&mut self, agent: AgentId, choice: &ModelChoice) {
        let ids = providers::ids();
        let (provider, wire_id) = names::read(&choice.id, &ids, &self.routing.main_provider);
        if agent == AgentId::MAIN {
            self.routing.main_provider = provider;
            self.model = wire_id;
            self.effort = choice.effort.clone();
        } else {
            let mut choice = choice.clone();
            choice.id = wire_id;
            self.routing.children.insert(agent, choice);
            self.routing.child_providers.insert(agent, provider);
        }
    }

    /// The provider id of `agent`'s active model (`openai`, `kimi`, `zai`).
    pub(super) fn provider_of(&self, agent: AgentId) -> &str {
        self.routing
            .child_providers
            .get(&agent)
            .map_or(self.routing.main_provider.as_str(), String::as_str)
    }

    /// The model and effort of `agent`'s next request.
    pub(super) fn named(&self, agent: AgentId) -> (&str, Option<&str>) {
        match self.routing.children.get(&agent) {
            Some(choice) => (&choice.id, choice.effort.as_deref()),
            None => (&self.model, self.effort.as_deref()),
        }
    }

    /// Register a dedicated endpoint for `provider_id` (used by multi-provider
    /// loopback tests so each provider key reaches its own host only, #1124/#1125).
    #[cfg(test)]
    pub fn add_provider_endpoint(&mut self, provider_id: &str, endpoint: super::Endpoint) {
        self.routing
            .extra_endpoints
            .insert(provider_id.to_owned(), endpoint);
    }

    /// Resolve the endpoint and plan flag for `agent`'s active provider (#1124, #1125).
    pub(super) fn endpoint_for(
        &mut self,
        agent: AgentId,
    ) -> Result<(super::Endpoint, bool), String> {
        let prov = self.provider_of(agent).to_owned();
        if let Some(ep) = self.routing.extra_endpoints.get(&prov) {
            return Ok((ep.clone(), false));
        }
        let Some(source) = self.source.as_ref() else {
            return Ok((self.endpoint.clone(), self.plan));
        };
        if self.tape.replaying() {
            return Ok((self.endpoint.clone(), self.plan));
        }
        if prov == source.provider().id {
            let provider = source.provider();
            let secret = source.resolve()?;
            self.endpoint.key =
                providers::key::Held::of(provider, secret, self.plan, Some(&self.endpoint.base));
            if self.plan && !self.endpoint.key.reaches(&self.endpoint.base) {
                return Err(format!(
                    "a ChatGPT sign-in works only with {}: unset {}, or use an API key",
                    provider.base, provider.base_var
                ));
            }
            return Ok((self.endpoint.clone(), self.plan));
        }
        let row = providers::by_id(&prov).unwrap_or(*source.provider());
        let target = source.of(row);
        let plan = target.plan();
        let secret = target.resolve()?;
        let ep = super::endpoint::resolve_source(&target, secret)?;
        if plan && !ep.key.reaches(&ep.base) {
            return Err(format!(
                "a ChatGPT sign-in works only with {}: unset {}, or use an API key",
                row.base, row.base_var
            ));
        }
        Ok((ep, plan))
    }

    /// The wire protocol and reasoning-keep flag for `agent`'s active provider.
    pub(super) fn wire_for(&self, agent: AgentId) -> (providers::Wire, bool) {
        if let Some(sent) = self.sent.get(&agent) {
            return (sent.wire, sent.keeps);
        }
        let prov = self.provider_of(agent);
        if let Some(ep) = self.routing.extra_endpoints.get(prov) {
            return (ep.wire, ep.keeps);
        }
        if self.source.is_some()
            && let Some(row) = providers::by_id(prov)
        {
            return (row.wire, row.keeps);
        }
        (self.endpoint.wire, self.endpoint.keeps)
    }

    /// The model and route a reply belongs to. Summaries are synchronous.
    pub(super) fn responding(&self, agent: AgentId) -> (&str, bool) {
        match self.sent.get(&agent) {
            Some(sent) => (&sent.model, sent.plan),
            None => (self.named(agent).0, self.plan),
        }
    }

    /// A plan offers some models and not others: say which, when a request
    /// failed over its model.
    fn over_model(&self, agent: AgentId, why: &str) -> Option<String> {
        let (model, plan) = self.responding(agent);
        if !plan || self.tape.replaying() || !why.contains("model") {
            return None;
        }
        let offered = super::plan::offered(&self.endpoint.catalog().ok()?);
        (!offered.is_empty() && !offered.iter().any(|one| one == model)).then(|| {
            let next = match agent {
                AgentId::MAIN => ": choose one with /model",
                _ => "",
            };
            format!("{why}; your plan offers {}{next}", offered.join(", "))
        })
    }

    pub(super) fn failed(
        &self,
        agent: AgentId,
        text: String,
        why: &str,
    ) -> Vec<writfold_harness::port::ModelStep> {
        let more = self.over_model(agent, why);
        let mut why = more.unwrap_or_else(|| why.to_owned());
        if agent != AgentId::MAIN {
            let lower = why.to_ascii_lowercase();
            let is_limit = lower.contains("429")
                || lower.contains("limit")
                || lower.contains("quota")
                || lower.contains("spent");
            if is_limit
                && let Some(row) = providers::by_id(self.provider_of(agent))
                && !why.contains(row.name)
            {
                why = format!("{}: {why}", row.name);
            }
        }
        let mut scrubbed = self.endpoint.key.secret().scrub(&why);
        for ep in self.routing.extra_endpoints.values() {
            scrubbed = ep.key.secret().scrub(&scrubbed);
        }
        let mut steps = Vec::new();
        if !text.is_empty() {
            steps.push(writfold_harness::port::ModelStep::Text(text));
        }
        steps.push(writfold_harness::port::ModelStep::Failed(scrubbed));
        steps
    }
}
