//! Cancellation, one flag per agent (#529). A stop sets the flags of the
//! agents it names and only those: another agent's request in flight, in a
//! sibling's subtree, goes on untouched. A flag is read by the request that
//! agent has in flight; the engine's interrupt for the agent settles it
//! again, with every flag the same stop set.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use writfold_harness::id::AgentId;

#[derive(Default)]
struct Inner {
    flags: BTreeMap<u32, Arc<AtomicBool>>,
    /// What each stop set, by the agent it was asked for.
    groups: BTreeMap<u32, Vec<u32>>,
}

/// The cancel flags of a session, keyed by agent.
#[derive(Default)]
pub struct Cancels {
    inner: Mutex<Inner>,
}

impl Cancels {
    fn locked(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The flag a request of `agent` watches.
    pub fn flag(&self, agent: AgentId) -> Arc<AtomicBool> {
        self.locked().flags.entry(agent.0).or_default().clone()
    }

    /// End the requests in flight of `agents` (a stop for `root` and what
    /// is below it), and no other agent's.
    pub fn stop(&self, root: AgentId, agents: &[AgentId]) {
        let mut inner = self.locked();
        for agent in agents {
            inner
                .flags
                .entry(agent.0)
                .or_default()
                .store(true, Ordering::Relaxed);
        }
        inner
            .groups
            .insert(root.0, agents.iter().map(|agent| agent.0).collect());
    }

    /// The engine took `root`'s interrupt, or `root` has a new prompt: the
    /// flags its stop set, and its own, are down again.
    pub fn settle(&self, root: AgentId) {
        let mut inner = self.locked();
        let mut down = inner.groups.remove(&root.0).unwrap_or_default();
        down.push(root.0);
        for agent in down {
            if let Some(flag) = inner.flags.get(&agent) {
                flag.store(false, Ordering::Relaxed);
            }
        }
    }
}

#[cfg(test)]
mod tests;
