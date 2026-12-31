//! Retained results (#534, #1838): output a tool cut is kept in the
//! session's private directory (`<git-dir>/writfold/results/<session>/`,
//! never in the KB) and addressed per agent as `result:<local-call>`;
//! `read result:<call> La-Lb` returns it with a receipt. Also serves
//! `read agent:<path>` and `read agents:` using Core's proved
//! `native::names::read_access` tree relation.
mod fleet;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use writfold_harness::id::{AgentId, CallId};

/// The most a tool retains of one result; what is past it is counted, not kept.
pub const RETAIN: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub(crate) struct Roster {
    agents: BTreeMap<AgentId, (Option<AgentId>, String)>,
    calls: BTreeMap<CallId, (AgentId, u64)>,
}

/// Where this session keeps what its tools cut, and its background task
/// manager (`read task:N`, #989). `None` keeps nothing on disk.
#[derive(Clone, Debug)]
pub struct Retained {
    pub dir: Option<PathBuf>,
    /// The session's journal, which `read agent:<path>` and `read agents:` read from.
    pub journal: Option<PathBuf>,
    /// Background task manager shared by `run`, `read`, and `task` (#989).
    pub tasks: super::tasks::TaskManager,
    /// Maximum runtime in hours for background tasks (`[tasks] hours`).
    pub tasks_hours: u64,
    /// Live agent addresses and per-agent call numbers (#1838).
    pub(crate) roster: Arc<Mutex<Roster>>,
    /// Session-scoped store of script-proposed changes for `read change:N` (#1865).
    pub proposals: crate::compose::proposal::ProposalStore,
}

impl Default for Retained {
    fn default() -> Self {
        Retained {
            dir: None,
            journal: None,
            tasks: super::tasks::TaskManager::default(),
            tasks_hours: crate::roots::tasks_cfg::DEFAULT_HOURS,
            roster: Arc::default(),
            proposals: crate::compose::proposal::ProposalStore::default(),
        }
    }
}

impl Retained {
    /// Where session `session` keeps its results, given the private Git directory.
    pub fn in_git_dir(git_dir: &std::path::Path, session: &str) -> Self {
        let dir = Some(git_dir.join("writfold").join("results").join(session));
        Self {
            tasks: super::tasks::TaskManager::in_dir(dir.clone()),
            dir,
            journal: Some(crate::journal::path(git_dir, session)),
            tasks_hours: crate::roots::tasks_cfg::DEFAULT_HOURS,
            roster: Arc::default(),
            proposals: crate::compose::proposal::ProposalStore::default(),
        }
    }

    /// Record an agent's host-assigned address and parent (#1838).
    pub fn addressed(&self, agent: AgentId, parent: Option<AgentId>, address: &str) {
        let mut roster = self.roster.lock().unwrap_or_else(PoisonError::into_inner);
        roster.agents.insert(agent, (parent, address.to_owned()));
    }

    /// Record a call's per-agent 1-based number (#1838).
    pub fn record_call(&self, agent: AgentId, call: CallId, local: u64) {
        let mut roster = self.roster.lock().unwrap_or_else(PoisonError::into_inner);
        roster.calls.insert(call, (agent, local));
    }

    pub(super) fn roster_agents(&self) -> Vec<(AgentId, (Option<AgentId>, String))> {
        let roster = self.roster.lock().unwrap_or_else(PoisonError::into_inner);
        roster
            .agents
            .iter()
            .map(|(id, info)| (*id, info.clone()))
            .collect()
    }

    /// Per-agent call number for `call`, falling back to `call.0` in direct tests.
    fn local_of(&self, agent: AgentId, call: CallId) -> u64 {
        let roster = self.roster.lock().unwrap_or_else(PoisonError::into_inner);
        roster
            .calls
            .get(&call)
            .filter(|(owner, _)| *owner == agent)
            .map_or(call.0, |(_, local)| *local)
    }

    /// Keep `bytes` as `agent`'s call `call`'s result under its per-agent number;
    /// returns that per-agent number when kept, `None` when nothing was kept.
    pub fn keep_for(&self, agent: AgentId, call: CallId, bytes: &[u8]) -> Option<u64> {
        let local = self.local_of(agent, call);
        let name = format!("a{}-{local}", agent.0);
        self.keep_named(&name, bytes).then_some(local)
    }

    /// Write `bytes` to `name` in the retained results directory.
    /// Named `keep` for `tool_effects::EXEMPT` (the session's own store).
    fn keep_named(&self, name: &str, bytes: &[u8]) -> bool {
        self.keep(CallId(0), (name, bytes))
    }

    /// Keep `bytes` in the retained results directory; `false` when nothing was kept.
    fn keep(&self, call: CallId, named: (&str, &[u8])) -> bool {
        let Some(dir) = &self.dir else {
            return false;
        };
        let file = if named.0.is_empty() {
            call.0.to_string()
        } else {
            named.0.to_owned()
        };
        std::fs::create_dir_all(dir).is_ok() && std::fs::write(dir.join(file), named.1).is_ok()
    }

    /// Read `agent:<path>` as `reader`, enforcing Core's tree relation (#1838).
    pub fn read_agent(&self, reader: AgentId, path: &str) -> Result<Vec<u8>, String> {
        fleet::read_agent(self, reader, path)
    }

    /// List agents visible to `reader` (`agents:`, #1838).
    pub fn list_agents(&self, reader: AgentId) -> Result<Vec<u8>, String> {
        fleet::list_agents(self, reader)
    }

    /// What was kept for `agent`'s per-agent result number `id`, falling back
    /// to unprefixed `id` for direct unit-test files.
    pub fn get_for(&self, agent: AgentId, id: CallId) -> Option<Vec<u8>> {
        let dir = self.dir.as_ref()?;
        std::fs::read(dir.join(format!("a{}-{}", agent.0, id.0)))
            .ok()
            .or_else(|| std::fs::read(dir.join(id.0.to_string())).ok())
    }

    /// What was kept for `call`.
    #[cfg(test)]
    pub fn get(&self, call: CallId) -> Option<Vec<u8>> {
        self.get_for(AgentId::MAIN, call)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use writfold_runtime::testdir::Dir;

    #[test]
    fn a_result_is_addressed_by_its_call_and_comes_back_exact() -> std::io::Result<()> {
        use crate::read_address::{Address, resolve};
        assert_eq!(resolve("result:7"), Ok(Address::Result(CallId(7))));
        for bad in ["result:", "result:x", "result:-1"] {
            assert!(resolve(bad).is_err(), "{bad}");
        }
        assert_eq!(
            resolve("src/result:7"),
            Ok(Address::File("src/result:7".into()))
        );
        let dir = Dir::new("retain")?;
        let kept = Retained::in_git_dir(&dir, "s1");
        assert!(kept.keep(CallId(3), ("", b"a\nb\n")));
        assert_eq!(kept.get(CallId(3)), Some(b"a\nb\n".to_vec()));
        assert_eq!(kept.get(CallId(4)), None);
        assert!(!Retained::default().keep(CallId(3), ("", b"x")));
        Ok(())
    }
}
