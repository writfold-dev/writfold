//! The provider's own output items, sent back to it (#912). A reasoning
//! item is opaque: nothing here reads it, and it goes nowhere but the
//! private journal and a request to the provider, account and model that
//! made it, which the mark beside it says. When those change, or the
//! provider refuses what it is sent back, the items are dropped and the
//! operator is told that the cached start ends there.
use super::Adapter;
use serde_json::Value;
use sha2::{Digest, Sha256};
use writfold_harness::{id::AgentId, port::ModelStep};

/// One response's output items, standing for `covers` items of the
/// conversation from `at`.
#[derive(Clone, Debug)]
pub struct Kept {
    pub at: usize,
    pub covers: usize,
    pub mark: String,
    pub items: Vec<String>,
}

impl Kept {
    pub fn wire(&self) -> impl Iterator<Item = Value> {
        self.items.iter().filter_map(|item| parsed(item))
    }
}

fn parsed(item: &str) -> Option<Value> {
    serde_json::from_str(item).ok()
}

/// Whether the items hold words of the model's.
pub fn says(items: &[String]) -> bool {
    (items.iter()).filter_map(|item| parsed(item)).any(|item| {
        let said = item["content"]
            .as_str()
            .is_some_and(|said| !said.is_empty());
        item["type"] == "message" || (item["role"] == "assistant" && said)
    })
}

/// The calls among the items, as the provider named them: none unless they
/// are `count`.
pub fn calls(items: &[String], count: usize) -> Option<Vec<(String, String, String)>> {
    let field = |item: &Value, key: &str| item[key].as_str().unwrap_or_default().to_owned();
    let mut calls = Vec::new();
    for item in items.iter().filter_map(|item| parsed(item)) {
        if item["type"] == "function_call" {
            let named = field(&item, "name");
            calls.push((field(&item, "call_id"), named, field(&item, "arguments")));
        }
        for one in item["tool_calls"].as_array().into_iter().flatten() {
            let function = &one["function"];
            let named = field(function, "name");
            calls.push((field(one, "id"), named, field(function, "arguments")));
        }
    }
    (calls.len() == count).then_some(calls)
}

/// Who made `items`: a digest over them and `owner`, so no two marks of one
/// account are alike and none says which account it is.
fn mark(owner: &str, items: &[String]) -> String {
    let mut hash = Sha256::new();
    for part in std::iter::once(owner).chain(items.iter().map(String::as_str)) {
        hash.update(part.len().to_le_bytes());
        hash.update(part.as_bytes());
    }
    (hash.finalize().iter())
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Whether a failure is the provider refusing items it was sent back.
fn refused(why: &str) -> bool {
    let from_provider = [
        "the provider answered 400",
        "the provider failed",
        "the provider sent",
    ];
    let why = why.to_lowercase();
    from_provider.iter().any(|start| why.starts_with(start))
        && ["encrypted", "reasoning", "input item", "item with id"]
            .iter()
            .any(|word| why.contains(word))
}

impl Adapter {
    /// The provider, the route, the model and the account a request is for.
    /// None when no one is signed in, and then no request is sent either.
    fn owner(&self, agent: AgentId) -> Option<String> {
        let (model, _) = self.named(agent);
        if self.tape.replaying() {
            return Some(format!("replay\n{model}"));
        }
        let account = match &self.source {
            Some(source) => source.account()?,
            None => self.endpoint.key.secret().reveal().to_owned(),
        };
        let route = if self.plan { "plan" } else { "key" };
        Some(format!(
            "{}\n{route}\n{model}\n{account}",
            self.endpoint.base
        ))
    }

    /// Before a request: items that someone else made are not sent to this
    /// one.
    pub(super) fn drop_foreign(&mut self, agent: AgentId) {
        let Some(owner) = self.owner(agent) else {
            return;
        };
        let count = self
            .history
            .drop_kept(agent, |kept| kept.mark != mark(&owner, &kept.items));
        if count > 0 {
            self.told.insert(
                agent,
                format!("cache break: {count} output items another account or model made are not sent again"),
            );
        }
    }

    /// Keep a completed response's items, and the step that journals them.
    pub(super) fn kept(&mut self, agent: AgentId, items: Vec<String>) -> Option<ModelStep> {
        if items.is_empty() {
            return None;
        }
        let mark = mark(&self.owner(agent)?, &items);
        self.history.keep(agent, &items, &mark);
        Some(ModelStep::Items { items, mark })
    }

    /// The steps of a reply, after what has to be said about the items: a
    /// refusal of them drops them and asks for the request once more. It
    /// cannot ask twice, since nothing is left to drop.
    pub(super) fn after(&mut self, agent: AgentId, mut steps: Vec<ModelStep>) -> Vec<ModelStep> {
        let refusal = steps.iter().find_map(|step| match step {
            ModelStep::Failed(why) if refused(why) => Some(why.clone()),
            _ => None,
        });
        if let Some(why) = refusal {
            let count = self.history.drop_kept(agent, |_| true);
            if count > 0 {
                return vec![ModelStep::Again(format!(
                    "cache break: {count} output items are not sent again, and the request is sent once more without them: {why}"
                ))];
            }
        }
        if let Some(told) = self.told.remove(&agent) {
            steps.insert(0, ModelStep::Dropped(told));
        }
        steps
    }
}
