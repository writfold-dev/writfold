//! The engine's part of a child's model (#975): what the host told it, what
//! `/model` chose since, and the choice made at `subagent-start`.
use super::{Engine, spawn_args::Options};
use crate::{
    children::Source,
    children::{Ask, Picked, Told},
    event::{Command, ModelChoice, Released, View},
    id::AgentId,
    profile::Profile,
};

impl Engine {
    /// The host told the lists. Where they change what a child may have
    /// since they were last told (#1010), the main agent reads the new row
    /// with its next request.
    pub(crate) fn told_children(&mut self, told: Told) {
        let session = self.chosen.as_ref().unwrap_or(&told.session);
        let changed = (self.children.as_ref())
            .is_some_and(|before| before.offered(session) != told.offered(session));
        let now = changed.then(|| {
            let now = Told {
                session: session.clone(),
                ..told.clone()
            };
            now.briefing().unwrap_or_else(|| {
                "A child may now run on your own model only: omit `model` and `effort`.".to_owned()
            })
        });
        if let (Some(text), Some(main)) = (now, self.agents.get_mut(&AgentId::MAIN)) {
            main.released.push(Released::Note {
                source: "children".to_owned(),
                text,
            });
        }
        self.children = Some(told);
    }

    /// The main agent's model, said before the first request that names it:
    /// the view counts each response on the model its request named.
    pub(super) fn say_model(&mut self, out: &mut Vec<Command>) {
        let told = self.children.as_ref().map(|told| &told.session);
        let Some(now) = self.chosen.as_ref().or(told) else {
            return;
        };
        if self.said_model.as_ref() == Some(now) {
            return;
        }
        self.said_model = Some(now.clone());
        let choice = self.shown_choice(now);
        out.push(Command::Show(View::AgentModel {
            agent: AgentId::MAIN,
            choice,
            source: Source::Session,
        }));
    }

    /// `/model`: the main agent's from its next request, and what a child
    /// started from now inherits.
    pub(super) fn use_model(&mut self, mut choice: ModelChoice, out: &mut Vec<Command>) {
        let mut keep_provs = Vec::new();
        if let Some(told) = self.children.as_ref() {
            let session = self.chosen.as_ref().unwrap_or(&told.session);
            keep_provs.push(told.provider(session));
            choice.id = told.full(session, &choice.id);
            keep_provs.push(told.provider(&choice));
        }
        for prov in keep_provs {
            self.allow_provider(prov);
        }
        self.chosen = Some(choice.clone());
        out.push(Command::Use {
            agent: AgentId::MAIN,
            choice: choice.clone(),
        });
        out.push(Command::Show(View::Model(self.shown_choice(&choice))));
    }

    /// A choice as screens read it: the session's provider is not named.
    fn shown_choice(&self, choice: &ModelChoice) -> ModelChoice {
        let mut shown = choice.clone();
        if let Some(told) = self.children.as_ref() {
            let session = self.chosen.as_ref().unwrap_or(&told.session);
            shown.id = told.shown(session, &choice.id);
        }
        shown
    }

    /// Name the child's model to the view and the adapter, and add it to
    /// what its spawn says.
    pub(super) fn name_model(
        child: AgentId,
        picked: Option<Picked>,
        given: String,
        out: &mut Vec<Command>,
    ) -> String {
        let Some(picked) = picked else {
            return given;
        };
        let line = picked.line();
        out.push(Command::Show(View::AgentModel {
            agent: child,
            choice: ModelChoice {
                id: picked.shown,
                effort: picked.choice.effort.clone(),
            },
            source: picked.source,
        }));
        out.push(Command::Use {
            agent: child,
            choice: picked.choice,
        });
        format!("{given}\n{line}")
    }

    /// What the child of this spawn runs on, or the refusal; `None` when the
    /// host told nothing of models.
    pub(super) fn pick_model(
        &self,
        options: &Options,
        profile: Option<&Profile>,
        more: Option<String>,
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
        let mut told = std::borrow::Cow::Borrowed(told);
        if let Some(id) = more {
            let id = crate::children::Listed {
                id,
                ..Default::default()
            };
            told.to_mut().operator.push(id);
        }
        told.pick(session, spawn, declared).map(Some)
    }
}
