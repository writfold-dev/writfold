//! Journal-backed agent roster, tree-relation reads (`read agent:<path>`),
//! and visible-agent listing (`read agents:`) (#1838).
//!
//! Whom an agent may read is decided by Core's proved `native::names::read_access`:
//! - owned child -> full transcript
//! - sibling -> final result only (never internal calls/transcript)
//! - parent, niece, uncle, distant, self -> denied as non-existent (`no agent at PATH`)
use super::Retained;
use crate::journal::Line;
use std::collections::{BTreeMap, VecDeque};
use writfold_core::native::names::{ReadAccess, read_access};
use writfold_harness::{
    engine::{Engine, report::How},
    event::{Command, Event, Released, View},
    id::{AgentId, CallId},
    tool::{Kind, Status},
};

/// One agent's state folded from the session journal (and live roster).
#[derive(Clone, Debug)]
pub(crate) struct AgentInfo {
    pub id: AgentId,
    pub parent: Option<AgentId>,
    pub address: String,
    pub finished: bool,
    pub resting: bool,
    pub turns: usize,
    pub requests_used: u64,
    pub report: Option<String>,
}

#[derive(Default)]
struct FoldState {
    turns: BTreeMap<AgentId, usize>,
    ended_children: VecDeque<AgentId>,
    spawn_to_child: BTreeMap<CallId, AgentId>,
    reports: BTreeMap<AgentId, String>,
    last_said: BTreeMap<AgentId, String>,
}

impl FoldState {
    fn step_command(&mut self, command: Command) {
        match command {
            Command::Show(View::Prompt { agent, .. }) => {
                let count = self.turns.entry(agent).or_default();
                *count = count.saturating_add(1);
            }
            Command::Show(View::TurnEnded { agent, .. }) if agent != AgentId::MAIN => {
                self.ended_children.push_back(agent);
            }
            Command::Release(release)
                if release.kind == Kind::Spawn && release.how == How::Result(Status::Ok) =>
            {
                if let Some(child) = self.ended_children.pop_front() {
                    self.spawn_to_child.insert(release.call, child);
                }
            }
            Command::Request { released, .. } => self.record_results(released),
            _ => {}
        }
    }

    fn record_results(&mut self, released: Vec<Released>) {
        for item in released {
            if let Released::Result { call, outcome } = item
                && let Some(&child) = self.spawn_to_child.get(&call)
            {
                self.reports.insert(child, outcome.text);
            }
        }
    }
}

/// Fold every agent in `rows` by stepping a fresh engine, merged with any
/// live addresses registered in `retained`.
pub(crate) fn fold_agents(rows: &[Line], retained: &Retained) -> BTreeMap<AgentId, AgentInfo> {
    let mut engine = Engine::new().0.with_digest(crate::digest::of);
    let mut state = FoldState::default();
    for row in rows {
        if let Line::Applied(Event::ModelText { agent, text }) = row {
            state.last_said.entry(*agent).or_default().push_str(text);
        }
        if let Line::Applied(event) = row {
            for command in engine.step(event.clone()) {
                state.step_command(command);
            }
        }
    }

    let mut out = BTreeMap::new();
    for agent in engine.agents() {
        let Some(address) = writfold_harness::engine::address_of(&engine, agent) else {
            continue;
        };
        let finished = writfold_harness::engine::is_finished(&engine, agent);
        let resting = writfold_harness::engine::is_resting(&engine, agent);
        let report = state.reports.remove(&agent).or_else(|| {
            (finished || resting)
                .then(|| state.last_said.get(&agent).cloned())
                .flatten()
                .filter(|s| !s.is_empty())
        });
        out.insert(
            agent,
            AgentInfo {
                id: agent,
                parent: writfold_harness::engine::parent_of(&engine, agent),
                address: address.to_owned(),
                finished,
                resting,
                turns: state.turns.get(&agent).copied().unwrap_or(0),
                requests_used: writfold_harness::engine::requests_used(&engine, agent),
                report,
            },
        );
    }
    for (agent, (parent, address)) in retained.roster_agents() {
        out.entry(agent).or_insert_with(|| AgentInfo {
            id: agent,
            parent,
            address,
            finished: false,
            resting: false,
            turns: state.turns.get(&agent).copied().unwrap_or(0),
            requests_used: 0,
            report: state
                .last_said
                .get(&agent)
                .cloned()
                .filter(|s| !s.is_empty()),
        });
    }
    out
}

/// Read `agent:<path>` as `reader`, enforcing Core's proved `read_access` tree relation.
pub(crate) fn read_agent(
    retained: &Retained,
    reader: AgentId,
    path: &str,
) -> Result<Vec<u8>, String> {
    let Some(at) = &retained.journal else {
        return Err(format!("error: no agent at {path}"));
    };
    let Some(read) = crate::journal::read(at)? else {
        return Err(format!("error: no agent at {path}"));
    };
    let agents = fold_agents(&read.rows, retained);
    let Some(target) = agents.values().find(|info| info.address == path) else {
        return Err(format!("error: no agent at {path}"));
    };
    let reader_parent = agents
        .get(&reader)
        .and_then(|info| info.parent)
        .map(|p| p.0);
    let target_parent = target.parent.map(|p| p.0);
    match read_access(false, reader.0, reader_parent, target.id.0, target_parent) {
        ReadAccess::Denied => Err(format!("error: no agent at {path}")),
        ReadAccess::Transcript => crate::journal::transcript::of(&read.rows, target.id)
            .map(String::into_bytes)
            .ok_or_else(|| format!("error: no agent at {path}")),
        ReadAccess::ResultOnly => {
            let text = match (&target.report, target.finished) {
                (Some(report), _) => {
                    if report.ends_with('\n') {
                        report.clone()
                    } else {
                        format!("{report}\n")
                    }
                }
                (None, true) => format!("{path} ended with no result\n"),
                (None, false) => format!("{path} is still running and has no result yet\n"),
            };
            Ok(text.into_bytes())
        }
    }
}

/// List every agent `reader` may see (`agents:`), plus the count of hidden agents.
pub(crate) fn list_agents(retained: &Retained, reader: AgentId) -> Result<Vec<u8>, String> {
    let rows = match &retained.journal {
        Some(at) => crate::journal::read(at)?
            .map(|r| r.rows)
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let agents = fold_agents(&rows, retained);
    let reader_parent = agents
        .get(&reader)
        .and_then(|info| info.parent)
        .map(|p| p.0);
    let mut lines = Vec::new();
    let mut hidden: usize = 0;
    for target in agents.values() {
        if target.id == reader {
            continue;
        }
        let target_parent = target.parent.map(|p| p.0);
        match read_access(false, reader.0, reader_parent, target.id.0, target_parent) {
            ReadAccess::Denied => {
                hidden = hidden.saturating_add(1);
            }
            access @ (ReadAccess::Transcript | ReadAccess::ResultOnly) => {
                let rel = match access {
                    ReadAccess::Transcript => "owned",
                    ReadAccess::ResultOnly => "sibling",
                    ReadAccess::Denied => continue,
                };
                let state = if target.finished {
                    "closed"
                } else if target.resting {
                    "rests"
                } else {
                    "works"
                };
                lines.push(format!(
                    "{}\t{rel}\t{state}\tturn={}\trequests={}",
                    target.address, target.turns, target.requests_used
                ));
            }
        }
    }
    lines.push(format!("# visible={} hidden={hidden}", lines.len()));
    let mut text = lines.join("\n");
    text.push('\n');
    Ok(text.into_bytes())
}
