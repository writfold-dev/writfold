//! Owed steps the operator allowed once (#1702): an approval lets one
//! call through without meeting the rule's requirement. The proved kernels
//! in [`writfold_core::native::approval`] (`approve`, `renew`, `settled`)
//! track each step until its rule passes on its own.
use super::Engine;
use crate::{
    event::{Answer, Command, View},
    id::AgentId,
    tool::Call,
    turn::Ended,
};
use writfold_core::native::approval::{Owed, approve, renew, settled};

/// One owed step the operator allowed once and that has not yet been met.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PassedOwed {
    /// The agent whose call asked, used when re-checking the rule.
    pub owner: AgentId,
    /// The call that was refused twice and allowed once.
    pub call: Call,
    /// What is owed (the refusal's next step, else its reason).
    pub what: String,
    /// The step's state from [`writfold_core::native::approval`].
    pub state: Owed,
}

/// Join stop-owed text and passed-owed text into one status string.
pub(crate) fn combine_owes(stop: Option<String>, passed: Option<String>) -> Option<String> {
    match (stop, passed) {
        (Some(stop), Some(passed)) => Some(format!("{stop}; {passed}")),
        (Some(stop), None) => Some(stop),
        (None, Some(passed)) => Some(passed),
        (None, None) => None,
    }
}

fn format_passed(entries: &[PassedOwed]) -> Option<String> {
    let parts: Vec<String> = entries
        .iter()
        .filter(|entry| !settled(entry.state))
        .map(|entry| format!("{}, allowed once by you", entry.what))
        .collect();
    (!parts.is_empty()).then(|| parts.join("; "))
}

impl Engine {
    /// Record an owed step when the operator answers an `owed` box.
    /// `approval::approve` moves `Owing` to `Passed` on `Once`/`Session`
    /// and never to `Clear`.
    pub(super) fn note_passed_owed(
        &mut self,
        agent: AgentId,
        pos: usize,
        answer: Answer,
        out: &mut Vec<Command>,
    ) {
        let Some((call, what)) = self
            .agents
            .get(&agent)
            .and_then(|state| state.calls.get(pos))
            .filter(|held| held.owed_step)
            .and_then(|held| {
                let (reason, fix) = held.owed.as_ref()?;
                let what = fix.clone().unwrap_or_else(|| reason.clone());
                Some((held.call.clone(), what))
            })
        else {
            return;
        };
        let next = approve(Owed::Owing, Some(answer));
        if settled(next) || next != Owed::Passed {
            return;
        }
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let dup = state.passed_owed.iter().any(|entry| {
            entry.owner == agent
                && entry.call.tool == call.tool
                && entry.call.subject == call.subject
                && entry.what == what
        });
        if !dup {
            state.passed_owed.push(PassedOwed {
                owner: agent,
                call,
                what,
                state: next,
            });
        }
        out.push(Command::Show(View::Owes {
            agent,
            what: self.owes_view(agent),
        }));
    }

    /// Re-judge `agent`'s passed-owed steps from read-only policy results.
    /// Only being met clears a step (`approval::renew`, `approval::settled`).
    pub(super) fn renew_passed_owed(
        &mut self,
        agent: AgentId,
        met: &[bool],
        out: &mut Vec<Command>,
    ) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        for (entry, &was_met) in state.passed_owed.iter_mut().zip(met.iter()) {
            entry.state = renew(entry.state, was_met);
        }
        state.passed_owed.retain(|entry| !settled(entry.state));
        out.push(Command::Show(View::Owes {
            agent,
            what: self.owes_view(agent),
        }));
    }

    /// Promote `Ended::Settled` to `Ended::Unsettled` when `agent` still has
    /// unsettled passed-owed steps, emitting `View::Owes` before `TurnEnded`.
    pub(super) fn settle_owed_end(
        &mut self,
        agent: AgentId,
        how: Ended,
        out: &mut Vec<Command>,
    ) -> Ended {
        if self.owed_settled(agent) {
            return how;
        }
        let how = if how == Ended::Settled {
            Ended::Unsettled
        } else {
            how
        };
        if how == Ended::Unsettled {
            out.push(Command::Show(View::Owes {
                agent,
                what: self.owes_view(agent),
            }));
        }
        how
    }

    /// Re-emit `View::Owes` on a new prompt while `agent` has unsettled passed-owed steps.
    pub(super) fn keep_owed_on_prompt(&self, agent: AgentId, out: &mut Vec<Command>) {
        if !self.owed_settled(agent) {
            out.push(Command::Show(View::Owes {
                agent,
                what: self.owes_view(agent),
            }));
        }
    }

    /// Whether every owed step allowed once for `agent` has been met.
    pub(crate) fn owed_settled(&self, agent: AgentId) -> bool {
        self.agents
            .get(&agent)
            .is_none_or(|state| state.passed_owed.iter().all(|entry| settled(entry.state)))
    }

    /// Summary of unsettled passed-owed steps for `agent`.
    pub(crate) fn passed_owed_summary(&self, agent: AgentId) -> Option<String> {
        let state = self.agents.get(&agent)?;
        format_passed(&state.passed_owed)
    }

    /// Summary of passed-owed steps that would remain after applying `met`.
    pub(crate) fn passed_owed_after(&self, agent: AgentId, met: &[bool]) -> Option<String> {
        let state = self.agents.get(&agent)?;
        let kept: Vec<PassedOwed> = state
            .passed_owed
            .iter()
            .enumerate()
            .filter_map(|(idx, entry)| {
                let was_met = met.get(idx).copied().unwrap_or(false);
                let next = renew(entry.state, was_met);
                (!settled(next)).then(|| PassedOwed {
                    state: next,
                    ..entry.clone()
                })
            })
            .collect();
        format_passed(&kept)
    }

    /// Combined view string of stop-owed and passed-owed steps for `agent`.
    pub(crate) fn owes_view(&self, agent: AgentId) -> Option<String> {
        let state = self.agents.get(&agent)?;
        combine_owes(state.owed.clone(), format_passed(&state.passed_owed))
    }

    /// `(owner, call)` pairs for the driver to check read-only with `Policy::met_for`.
    pub(crate) fn passed_owed_checks(&self, agent: AgentId) -> Vec<(AgentId, Call)> {
        self.agents
            .get(&agent)
            .map(|state| {
                state
                    .passed_owed
                    .iter()
                    .filter(|entry| !settled(entry.state))
                    .map(|entry| (entry.owner, entry.call.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Report notes for a child ending with unsettled passed-owed steps.
    pub(super) fn passed_owed_notes(&self, agent: AgentId) -> Vec<String> {
        self.agents
            .get(&agent)
            .map(|state| {
                state
                    .passed_owed
                    .iter()
                    .filter(|entry| !settled(entry.state))
                    .map(|entry| {
                        format!(
                            "it ended with work still owed: {}, allowed once by you",
                            entry.what
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Propagate unsettled passed-owed steps from a finished child to its parent.
    pub(super) fn propagate_passed_owed(
        &mut self,
        child: AgentId,
        parent: AgentId,
        out: &mut Vec<Command>,
    ) {
        let items: Vec<PassedOwed> = self
            .agents
            .get(&child)
            .map(|state| {
                state
                    .passed_owed
                    .iter()
                    .filter(|entry| !settled(entry.state))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if items.is_empty() {
            return;
        }
        let Some(parent_state) = self.agents.get_mut(&parent) else {
            return;
        };
        let mut added = false;
        for item in items {
            let dup = parent_state.passed_owed.iter().any(|entry| {
                entry.owner == item.owner
                    && entry.call.tool == item.call.tool
                    && entry.call.subject == item.call.subject
                    && entry.what == item.what
            });
            if !dup {
                parent_state.passed_owed.push(item);
                added = true;
            }
        }
        if added {
            out.push(Command::Show(View::Owes {
                agent: parent,
                what: self.owes_view(parent),
            }));
        }
    }
}

#[cfg(test)]
mod tests;
