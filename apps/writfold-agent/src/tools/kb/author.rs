//! Who a statement through the `kb` tool is by (#1714): the host's words
//! for the model, and for a child its name too.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};
use writfold_harness::id::AgentId;
use writfold_harness::tool::Call;

/// The children's names, as the engine started them, and the project's
/// declared profiles.
#[derive(Clone, Debug, Default)]
pub struct Names {
    children: Arc<Mutex<BTreeMap<u32, String>>>,
    addresses: Arc<Mutex<BTreeMap<u32, String>>>,
    recorded_by_agent: Arc<Mutex<BTreeMap<u32, usize>>>,
    declared: Arc<Mutex<BTreeSet<String>>>,
}

impl Names {
    pub(crate) fn started(&self, agent: AgentId, name: &str) {
        let mut names = self.children.lock().unwrap_or_else(PoisonError::into_inner);
        names.insert(agent.0, name.to_owned());
    }

    pub(crate) fn addressed(&self, agent: AgentId, address: &str) {
        let mut addresses = self
            .addresses
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        addresses.insert(agent.0, address.to_owned());
    }

    /// Host-assigned path for `agent` (`main`, `main/c0`, ...), used as the
    /// ledger's actor (#1838).
    pub(crate) fn actor_of(&self, agent: u32) -> String {
        let addresses = self
            .addresses
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        addresses.get(&agent).cloned().unwrap_or_else(|| {
            if agent == 0 {
                "main".to_owned()
            } else {
                format!("agent-{agent}")
            }
        })
    }

    /// Increment and return `agent`'s 1-based ledger record number (#1838).
    pub(crate) fn next_record(&self, agent: u32) -> usize {
        let mut counts = self
            .recorded_by_agent
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let count = counts.entry(agent).or_default();
        *count = count.saturating_add(1);
        *count
    }

    /// The declared profiles: a child of one is recorded by its name. Any
    /// other name is the spawning model's own word and is not recorded.
    pub(crate) fn declare(&self, ids: impl IntoIterator<Item = String>) {
        let mut declared = self.declared.lock().unwrap_or_else(PoisonError::into_inner);
        declared.extend(ids);
    }

    /// `model:<id>`, with ` agent:<profile>` or ` agent:agent-<n>` for a
    /// child. The model is the one
    /// the provider wrote beside the call ([`Call::args`]), which the
    /// model's own words do not reach.
    pub(crate) fn author(&self, call: &Call) -> String {
        let args: serde_json::Value = serde_json::from_str(&call.args).unwrap_or_default();
        let model = args["model"].as_str().unwrap_or("unknown");
        if call.agent == AgentId::MAIN {
            return format!("model:{model}");
        }
        let names = self.children.lock().unwrap_or_else(PoisonError::into_inner);
        let addresses = self
            .addresses
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let declared = self.declared.lock().unwrap_or_else(PoisonError::into_inner);
        let number = call.agent.0;
        match names.get(&number).filter(|name| declared.contains(*name)) {
            Some(name) => format!("model:{model} agent:{name}"),
            None => match addresses.get(&number) {
                Some(path) => format!("model:{model} agent:{path}"),
                None => format!("model:{model} agent:agent-{number}"),
            },
        }
    }

    /// Structured host witness for a `kb` tool call (#1847).
    pub(crate) fn host_witness(
        &self,
        call: &Call,
        session: &str,
        operator_answered: bool,
    ) -> writfold_kb::workspace::HostWitness {
        if operator_answered {
            return writfold_kb::workspace::HostWitness {
                witness: writfold_core::author::Witness::Answer,
                session: None,
                agent: None,
                model: None,
            };
        }
        let args: serde_json::Value = serde_json::from_str(&call.args).unwrap_or_default();
        let model = args["model"].as_str().map(str::to_owned);
        let agent = if call.agent == AgentId::MAIN {
            Some("main".to_owned())
        } else {
            let names = self.children.lock().unwrap_or_else(PoisonError::into_inner);
            let addresses = self
                .addresses
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let declared = self.declared.lock().unwrap_or_else(PoisonError::into_inner);
            let number = call.agent.0;
            Some(
                match names.get(&number).filter(|name| declared.contains(*name)) {
                    Some(name) => name.clone(),
                    None => addresses
                        .get(&number)
                        .cloned()
                        .unwrap_or_else(|| format!("agent-{number}")),
                },
            )
        };
        writfold_kb::workspace::HostWitness {
            witness: writfold_core::author::Witness::Harness,
            session: Some(session.to_owned()),
            agent,
            model,
        }
    }
}
