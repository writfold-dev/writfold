//! What the session was told of its instruction files (#846): shown when
//! the host says it, with what moved since the session last ran, and kept
//! only for that comparison. Nothing here reaches a site.
use super::Engine;
use crate::{
    event::{Command, View},
    id::AgentId,
    instructions::{self, Told},
};

impl Engine {
    pub(crate) fn told_instructions(&mut self, told: Told, out: &mut Vec<Command>) {
        let before = self.instructions.replace(told);
        if let Some(now) = &self.instructions {
            out.push(Command::Show(View::Injected {
                agent: AgentId::MAIN,
                source: instructions::SOURCE.to_owned(),
                text: instructions::rows(now, before.as_ref()),
            }));
        }
    }

    /// What the host said of the instruction files, when it said it last.
    pub fn instructions(&self) -> Option<&Told> {
        self.instructions.as_ref()
    }
}
