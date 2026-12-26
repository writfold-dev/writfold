//! Changes to a request that `scripts/cache_probe.py` compares (#990).
//! Nothing here is on unless `WRITFOLD_CACHE_PROBE` names it, and none of
//! it is meant to stay as it is.
use super::INSTRUCTIONS;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use writfold_harness::id::AgentId;

#[derive(Debug, Default)]
pub(super) struct Probe {
    /// Ask why the request did not reuse the response before it.
    diagnose: bool,
    /// The instructions as the first developer item, with a breakpoint.
    head: bool,
    /// Each agent's last response.
    last: BTreeMap<AgentId, String>,
}

impl Probe {
    /// From `WRITFOLD_CACHE_PROBE`: `diagnose`, `head`, or both with a comma.
    pub(super) fn from_env() -> Self {
        let named = std::env::var("WRITFOLD_CACHE_PROBE").unwrap_or_default();
        let has = |word: &str| named.split(',').any(|one| one == word);
        Probe {
            diagnose: has("diagnose"),
            head: has("head"),
            last: BTreeMap::new(),
        }
    }

    pub(super) fn shape(&self, agent: AgentId, body: &mut Value) {
        if self.head {
            let row = json!({"role": "developer", "content": [{"type": "input_text",
                "text": INSTRUCTIONS, "prompt_cache_breakpoint": {"mode": "explicit"}}]});
            if let Some(input) = body["input"].as_array_mut() {
                input.insert(0, row);
            }
            if let Some(fields) = body.as_object_mut() {
                fields.remove("instructions");
            }
            body["prompt_cache_options"] = json!({"mode": "implicit", "ttl": "30m"});
        }
        if let Some(id) = self.last.get(&agent).filter(|_| self.diagnose) {
            body["prompt_cache_options"]["comparison_response_id"] = json!(id);
        }
    }

    /// Keep the ID of a response's terminal event.
    pub(super) fn answered(&mut self, agent: AgentId, last: Option<&Value>) {
        if let Some(id) = last.and_then(|event| event["response"]["id"].as_str()) {
            self.last.insert(agent, id.to_owned());
        }
    }
}
