//! Cancellation, one flag per agent (#529). A stop sets the flags of the
//! agents it names and only those: another agent's request in flight, in a
//! sibling's subtree, goes on untouched. A flag is read by the request that
//! agent has in flight; the engine's interrupt for the agent drops it, with
//! every flag the same stop set, and the next request gets a new one.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::Notify;
use writfold_harness::id::AgentId;

#[derive(Default)]
struct Inner {
    flags: BTreeMap<u32, Arc<AtomicBool>>,
    /// Async wakeups paired with each agent's flag so in-flight Tokio tasks
    /// cancel immediately without polling (#1895).
    wakes: BTreeMap<u32, Arc<Notify>>,
    /// What each stop set, by the agent it was asked for.
    groups: BTreeMap<u32, Vec<u32>>,
    /// The session is ending (#1545): every flag is up and stays up.
    ended: bool,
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
        let mut inner = self.locked();
        let ended = inner.ended;
        let flag = inner.flags.entry(agent.0).or_default();
        if ended {
            flag.store(true, Ordering::Relaxed);
        }
        flag.clone()
    }

    /// The async notifier paired with `agent`'s flag: woken immediately when
    /// `stop`, `withdraw`, or `end` cancels this agent.
    pub fn notify(&self, agent: AgentId) -> Arc<Notify> {
        let mut inner = self.locked();
        let notify = inner.wakes.entry(agent.0).or_default().clone();
        if inner.ended
            || inner
                .flags
                .get(&agent.0)
                .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            notify.notify_waiters();
        }
        notify
    }

    /// End every request in flight, and every later one as it starts: the
    /// session is ending.
    pub fn end(&self) {
        let mut inner = self.locked();
        inner.ended = true;
        for flag in inner.flags.values() {
            flag.store(true, Ordering::Relaxed);
        }
        for notify in inner.wakes.values() {
            notify.notify_waiters();
        }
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
            if let Some(notify) = inner.wakes.get(&agent.0) {
                notify.notify_waiters();
            }
        }
        inner
            .groups
            .insert(root.0, agents.iter().map(|agent| agent.0).collect());
    }

    /// The turn that asked for `agent`'s request has ended: end it. The
    /// next request of `agent` gets a flag of its own.
    pub fn withdraw(&self, agent: AgentId) {
        let mut inner = self.locked();
        if let Some(flag) = inner.flags.remove(&agent.0) {
            flag.store(true, Ordering::Relaxed);
        }
        if let Some(notify) = inner.wakes.remove(&agent.0) {
            notify.notify_waiters();
        }
    }

    /// The engine took `root`'s interrupt, or `root` has a new prompt: the
    /// flags its stop set, and its own, are dropped. A request still out
    /// keeps the one it watches, which stays up.
    pub fn settle(&self, root: AgentId) {
        let mut inner = self.locked();
        if inner.ended {
            return;
        }
        let mut down = inner.groups.remove(&root.0).unwrap_or_default();
        down.push(root.0);
        for agent in down {
            let up = |flag: &Arc<AtomicBool>| flag.load(Ordering::Relaxed);
            if inner.flags.get(&agent).is_some_and(up) {
                inner.flags.remove(&agent);
                inner.wakes.remove(&agent);
            }
        }
    }
}

#[cfg(test)]
mod tests;
