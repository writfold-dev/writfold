//! A rewind (#454): the operator goes back to before an earlier prompt,
//! between turns. The model's adapter cuts its conversation back to there,
//! and the engine forgets that prompt and every one after it, so the prompt
//! can be edited and sent again. Both halves are events, so a replay of the
//! journal holds the same prompts.
use super::Engine;
use crate::{
    event::{Command, View},
    id::AgentId,
};
use writfold_core::native::turn::Phase;

impl Engine {
    /// The place the prompt that now opens a turn of `agent` will have
    /// among those that reach the model: what a rewind to it says.
    pub(crate) fn opening(&self, agent: AgentId) -> Option<usize> {
        if !matches!(self.phase(agent), Some(Phase::Opening(_))) {
            return None;
        }
        let prompts = &self.agents.get(&agent)?.prompts;
        Some(prompts.iter().filter(|(_, passed)| *passed).count())
    }

    /// The operator asks to rewind `agent` to before prompt `keep`.
    pub(crate) fn rewind(&mut self, agent: AgentId, keep: usize, out: &mut Vec<Command>) {
        let notice = |text: &str| {
            Command::Show(View::Notice {
                agent,
                text: text.to_owned(),
            })
        };
        if self.phase(agent) != Some(Phase::Idle) {
            out.push(notice("a turn is running: nothing was rewound"));
            return;
        }
        let Some(state) = self.agents.get(&agent).filter(|s| keep < s.prompts.len()) else {
            out.push(notice("there is no such prompt: nothing was rewound"));
            return;
        };
        let passed = state
            .prompts
            .iter()
            .take(keep)
            .filter(|(_, passed)| *passed)
            .count();
        out.push(Command::Rewind {
            agent,
            keep,
            passed,
        });
    }

    /// The adapter answered: on `done` the prompts from `keep` on are gone.
    pub(crate) fn rewound(
        &mut self,
        agent: AgentId,
        keep: usize,
        done: bool,
        out: &mut Vec<Command>,
    ) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        if !done || keep >= state.prompts.len() {
            out.push(Command::Show(View::Notice {
                agent,
                text: "this model cannot go back: nothing was rewound".to_owned(),
            }));
            return;
        }
        state.prompts.truncate(keep);
        state.released.clear();
        out.push(Command::Show(View::Rewound { agent, keep }));
    }
}
