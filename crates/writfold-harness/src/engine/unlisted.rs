//! A spawn that names a model on no list (#1350): the model reaches farther
//! than the lists do, so it is asked about, held in open, and a yes may
//! write it into the operator's list.
use super::{Engine, spawn_args};
use crate::children::{Ask, Listed};
use crate::event::ModelChoice;
use crate::tool::{Call, Kind};

impl Engine {
    /// The model in full, and its effort, when this spawn names one that is
    /// refused only for not being on the operator's list: a project's list
    /// without it, an effort it may not have, or a provider nobody knows are
    /// refusals of their own. With no operator the refusal stays, and names
    /// what is allowed.
    pub(super) fn unlisted(&self, call: &Call) -> Option<ModelChoice> {
        let told = self.children.as_ref().filter(|_| !self.no_operator)?;
        let session = self.chosen.as_ref().unwrap_or(&told.session);
        let options = (call.kind == Kind::Spawn).then(|| spawn_args::options(&call.args))?;
        let named = options.model.as_deref()?;
        let profile = self.profiles.get(&call.subject);
        let declared = profile.map_or_else(Ask::default, |profile| Ask {
            model: profile.model.as_deref(),
            effort: profile.effort.as_deref(),
        });
        let spawn = Ask {
            model: Some(named),
            effort: options.effort.as_deref(),
        };
        if told.pick(session, spawn, declared).is_ok()
            || crate::names::near(named, &told.providers).is_some()
        {
            return None;
        }
        let mut with = told.clone();
        with.operator.push(Listed {
            id: told.full(session, named),
            ..Listed::default()
        });
        (with.pick(session, spawn, declared).ok()).map(|picked| picked.choice)
    }

    /// The model a yes to such a box, or open, lets this spawn have.
    pub(super) fn added(&self, call: &Call) -> Option<String> {
        self.unlisted(call).map(|model| model.id)
    }

    /// Put `call`'s unlisted model on the session's copy of the operator's
    /// list; the host writes it into their file.
    pub(super) fn list_model(&mut self, call: &Call) {
        let Some(choice) = self.unlisted(call) else {
            return;
        };
        if let Some(told) = self.children.as_mut() {
            told.operator.push(Listed {
                id: choice.id,
                ..Listed::default()
            });
        }
    }

    /// What the box of such a spawn says: the model, its provider and its
    /// effort.
    pub(super) fn model_row(&self, call: &Call) -> Option<String> {
        let choice = self.unlisted(call)?;
        let (provider, id) = choice.id.split_once('/').unwrap_or(("", &choice.id));
        let effort = choice.effort.as_deref().unwrap_or("default");
        let of = match provider {
            "" => String::new(),
            provider => format!(" of the provider {provider}"),
        };
        Some(format!(
            "the model {id}{of}, effort {effort}, is not on your list of child models"
        ))
    }
}
