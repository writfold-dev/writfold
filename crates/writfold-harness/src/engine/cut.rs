//! What a stopped turn leaves its agent to know (#1064): every call of the
//! step it was in gets its row, in the order written, and the next request
//! says which children the step had. A report that was recorded is the
//! spawn's result, as if the turn had gone on; a child stopped with the
//! turn is named, with where to read what it did.
use super::calls::running;
use super::{Engine, Released, Tree};
use crate::{
    id::{AgentId, CallId},
    tool::{Kind, Status},
};
use writfold_core::native::batch::Slot;

/// One child of the stopped step.
struct Left {
    call: CallId,
    agent: AgentId,
    address: String,
    /// The calls it had made, the running ones among them.
    calls: u64,
    own_tree: bool,
}

impl Engine {
    /// `agent`'s step is being cut short: say what each of its open calls
    /// came to. Called while the batch still holds them.
    pub(super) fn leave(&mut self, agent: AgentId, out: &mut Vec<super::Command>) {
        let left = self.children_of_step(agent);
        let Some(state) = self.agents.get(&agent) else {
            return;
        };
        // With no child and no result waiting, the adapter's own words for
        // the calls left open say all there is.
        let open: Vec<(usize, CallId, Kind)> = (state.batch.released..state.batch.size)
            .filter_map(|at| {
                let held = state.calls.get(at)?;
                Some((at, held.call.id, held.call.kind))
            })
            .collect();
        let slots = state.batch.slots;
        let answered = |at: usize| matches!(slots.get(at), Some(Slot::Answered(_)));
        if left.is_empty() && !open.iter().any(|(at, ..)| answered(*at)) {
            return;
        }
        for (at, call, kind) in open {
            if answered(at) {
                self.release(agent, call, out);
                continue;
            }
            let row = match left.iter().find(|child| child.call == call) {
                Some(child) if kind == Kind::Spawn => Released::Result {
                    call,
                    outcome: super::agents::report(Status::Error, child.stopped()),
                },
                _ => Released::Interrupted { call },
            };
            if let Some(state) = self.agents.get_mut(&agent) {
                state.released.push(row);
            }
        }
        self.note_children(agent, &left);
    }

    /// The children the calls of `agent`'s step started, in call order.
    fn children_of_step(&self, agent: AgentId) -> Vec<Left> {
        let Some(state) = self.agents.get(&agent) else {
            return Vec::new();
        };
        let mine = |call: CallId| state.calls.iter().any(|held| held.call.id == call);
        let mut left: Vec<Left> = (self.agents.iter())
            .filter_map(|(id, child)| {
                let (parent, call) = child.parent?;
                if parent != agent || !mine(call) {
                    return None;
                }
                let busy = running(child.batch, &child.calls).len();
                Some(Left {
                    call,
                    agent: *id,
                    address: child.address.clone(),
                    calls: (child.tally.calls)
                        .saturating_add(u64::try_from(busy).unwrap_or(u64::MAX)),
                    own_tree: matches!(child.tree, Tree::Own(_)),
                })
            })
            .collect();
        left.sort_by_key(|child| child.call);
        left
    }

    /// One note for all of them, after their calls' rows.
    fn note_children(&mut self, agent: AgentId, left: &[Left]) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        if left.is_empty() {
            return;
        }
        let each: Vec<String> = left
            .iter()
            .map(|child| {
                let status = (state.calls.iter())
                    .find(|held| held.call.id == child.call)
                    .and_then(|held| held.child_status);
                let ended = match status {
                    Some(Status::Ok) => "reported".to_owned(),
                    Some(Status::Error | Status::Lost) => "failed".to_owned(),
                    None => format!("stopped after {} calls", child.calls),
                };
                let (name, number) = (&child.address, child.agent.0);
                format!("{name} (agent {number}) {ended}, read agent:{number}")
            })
            .collect();
        state.released.push(Released::Note {
            source: "stopped".to_owned(),
            text: format!(
                "the last turn was stopped; its children: {}",
                each.join("; ")
            ),
        });
    }
}

impl Left {
    /// The result of its spawn call: it was stopped with the turn.
    fn stopped(&self) -> String {
        let (name, number) = (&self.address, self.agent.0);
        let mut text = format!(
            "stopped: the turn was interrupted while {name} (agent {number}) worked; it was stopped with the turn and made no report. It had made {} {}. What it did: read agent:{number}.",
            self.calls,
            if self.calls == 1 { "call" } else { "calls" }
        );
        if self.own_tree {
            text.push_str(&format!(" Its tree is kept: adopt {name}, or spawn again."));
        }
        text
    }
}
