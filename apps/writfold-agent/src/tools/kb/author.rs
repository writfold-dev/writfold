//! Who a statement through the `kb` tool is by (#1714): the host's words
//! for the model, and for a child its name too.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use writfold_harness::id::AgentId;
use writfold_harness::tool::Call;

/// The children's names, as the engine started them.
#[derive(Clone, Debug, Default)]
pub struct Names(Arc<Mutex<BTreeMap<u32, String>>>);

impl Names {
    pub(crate) fn started(&self, agent: AgentId, name: &str) {
        let mut names = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        names.insert(agent.0, name.to_owned());
    }

    /// `model:<id>`, with ` agent:<name>` for a child. The model is the one
    /// the provider wrote beside the call ([`Call::args`]), which the
    /// model's own words do not reach.
    pub(crate) fn author(&self, call: &Call) -> String {
        let args: serde_json::Value = serde_json::from_str(&call.args).unwrap_or_default();
        let model = args["model"].as_str().unwrap_or("unknown");
        if call.agent == AgentId::MAIN {
            return format!("model:{model}");
        }
        let names = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let number = call.agent.0;
        match names.get(&number).filter(|name| !name.is_empty()) {
            Some(name) => format!("model:{model} agent:{name}"),
            None => format!("model:{model} agent:agent-{number}"),
        }
    }
}
