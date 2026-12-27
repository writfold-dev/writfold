//! The open goal as the transcript and the status line show it (#1600): the
//! rows the host adds when one opens and closes, and how often a turn's end
//! was sent on.
use super::{BlockKind, Scene, block};
use crate::{
    decide::escape,
    drawn::drawn,
    goal::{self, Stated},
};
use writfold_harness::{engine::STOP_LIMIT, id::AgentId, site::Parts};

impl Scene {
    /// The goal that is open, as the rows name it.
    pub fn goal(&self) -> Option<&Stated> {
        self.goal.as_ref()
    }

    /// The early ends of the turn that runs, or ran last.
    pub fn early(&self) -> usize {
        self.early.0
    }

    /// What `/goal` says, as the operator reads it.
    pub fn goal_note(&mut self, words: &str) {
        self.note(&drawn(words));
    }

    /// A row of the host's about the goal; false for any other source.
    pub(super) fn goal_row(&mut self, agent: AgentId, source: &str, text: &str) -> bool {
        match source {
            goal::SET | goal::OPEN => {
                let read = Stated::decode(text);
                let stated = Stated {
                    words: escape(&read.words),
                    until: read.until.as_deref().map(escape),
                };
                let head = format!("Goal set: {}", stated.shown());
                self.goal = Some(stated);
                self.early = (0, false);
                if source == goal::SET {
                    self.closed(agent, head, "approved by you".to_owned());
                }
            }
            goal::END => {
                let Some(stated) = self.goal.take() else {
                    return true;
                };
                let (what, by) = match text.split_once(' ') {
                    Some(("passed", call)) => {
                        let command = stated.until.as_deref().unwrap_or_default();
                        (
                            "reached",
                            format!("{command} passed as the last call · #{}", escape(call)),
                        )
                    }
                    _ if text == "dropped" => ("dropped", "by you".to_owned()),
                    _ => ("reached", "you said so".to_owned()),
                };
                let head = format!("Goal {what}: {}", stated.shown());
                self.closed(agent, head, by);
            }
            goal::NOTE => {}
            _ => return false,
        }
        true
    }

    fn closed(&mut self, agent: AgentId, head: String, under: String) {
        let mut fresh = block(agent, BlockKind::Host, drawn(&head), false);
        fresh.body = drawn(&under);
        fresh.lines = 1;
        self.push(fresh);
    }

    /// Count a refused stop of the main agent, and give a goal's own the
    /// count of this turn. False for a goal's refusal past the bound: the
    /// turn's end says it.
    pub(super) fn count_early(&mut self, agent: AgentId, parts: Option<&mut Parts>) -> bool {
        if agent != AgentId::MAIN || parts.as_ref().is_some_and(|parts| parts.carried) {
            return true;
        }
        let (before, over) = self.early;
        let ends = if over { 1 } else { before.saturating_add(1) };
        self.early = (ends, false);
        match parts.filter(|parts| parts.rule.as_deref() == Some(goal::REFUSAL)) {
            Some(parts) => {
                parts.times = u32::try_from(ends).unwrap_or(u32::MAX);
                ends <= usize::from(STOP_LIMIT)
            }
            None => true,
        }
    }
}
