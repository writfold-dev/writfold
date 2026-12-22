//! The engine's part of a child's model (#975): what the host told it, what
//! `/model` chose since, and the choice made at `subagent-start`.
use super::{Engine, spawn_args::Options};
use crate::{
    children::{Ask, Picked, Told},
    event::{Command, ModelChoice},
    id::AgentId,
    profile::Profile,
};

impl Engine {
    pub(crate) fn told_children(&mut self, told: Told) {
        self.children = Some(told);
    }

    /// `/model`: the main agent's from its next request, and what a child
    /// started from now inherits.
    pub(super) fn use_model(&mut self, choice: ModelChoice, out: &mut Vec<Command>) {
        self.chosen = Some(choice.clone());
        out.push(Command::Use {
            agent: AgentId::MAIN,
            choice: choice.clone(),
        });
        out.push(Command::Show(crate::event::View::Model(choice)));
    }

    /// What the child of this spawn runs on, or the refusal; `None` when the
    /// host told nothing of models.
    pub(super) fn pick_model(
        &self,
        options: &Options,
        profile: Option<&Profile>,
    ) -> Result<Option<Picked>, String> {
        let Some(told) = self.children.as_ref() else {
            return Ok(None);
        };
        let session = self.chosen.as_ref().unwrap_or(&told.session);
        let spawn = Ask {
            model: options.model.as_deref(),
            effort: options.effort.as_deref(),
        };
        let declared = profile.map_or_else(Ask::default, |profile| Ask {
            model: profile.model.as_deref(),
            effort: profile.effort.as_deref(),
        });
        told.pick(session, spawn, declared).map(Some)
    }
}
