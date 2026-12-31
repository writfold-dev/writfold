//! A spawn that names a model on no list (#1350), or a child on another
//! provider than the session's (#1125): the model reaches farther than the
//! lists do, so it is asked about; a yes may allow the provider for this
//! session (and optionally for this project in `harness.toml`).
use super::{Engine, spawn_args};
use crate::children::{Ask, Listed};
use crate::event::ModelChoice;
use crate::id::AgentId;
use crate::standings::ProviderGoes;
use crate::tool::{Call, Kind};

/// A spawn targeting a provider outside the currently allowed set (#1125).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct CrossProvider {
    pub id: String,
    pub name: String,
    pub model: String,
    pub verdict: ProviderGoes,
}

impl Engine {
    /// Allow `provider` for the remainder of this session (#1124, #1125).
    pub fn allow_provider(&mut self, provider: impl Into<String>) {
        let provider = provider.into().to_ascii_lowercase();
        if !provider.is_empty() && !self.limits.allowed_providers.contains(&provider) {
            self.limits.allowed_providers.push(provider);
        }
    }

    /// Providers this project's content may currently go to in this session.
    pub fn allowed_providers(&self) -> Vec<String> {
        let session = self
            .children
            .as_ref()
            .map(|told| {
                let cur = self.chosen.as_ref().unwrap_or(&told.session);
                told.provider(cur)
            })
            .unwrap_or_default();
        self.standings
            .rules
            .allowed_providers(&session, &self.limits.allowed_providers)
    }
}

/// The model in full, and its effort, when this spawn names one that is
/// refused only for not being on the operator's list.
pub(super) fn unlisted(engine: &Engine, call: &Call) -> Option<ModelChoice> {
    let told = engine.children.as_ref().filter(|_| !engine.no_operator)?;
    let session = engine.chosen.as_ref().unwrap_or(&told.session);
    let options = (call.kind == Kind::Spawn).then(|| spawn_args::options(&call.args))?;
    let named = options.model.as_deref()?;
    let profile = engine.profiles.get(&call.subject);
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

/// Check whether a `spawn` call targets a provider that is not yet
/// allowed for this project/session (#1125). Grandchildren (`call.agent != MAIN`)
/// can never raise a consent box to widen the provider set (`Refuse`).
pub(super) fn cross_provider_spawn(engine: &Engine, call: &Call) -> Option<CrossProvider> {
    if call.kind != Kind::Spawn {
        return None;
    }
    let told = engine.children.as_ref()?;
    if told.providers.is_empty() {
        return None;
    }
    let session = engine.chosen.as_ref().unwrap_or(&told.session);
    let session_prov = told.provider(session);
    let options = spawn_args::options(&call.args);
    let profile = engine.profiles.get(&call.subject);
    let picked = engine
        .pick_model(&options, profile, added(engine, call))
        .ok()??;
    let target_prov = told.provider_of(session, &picked.choice.id);
    if target_prov.is_empty() || target_prov.eq_ignore_ascii_case(&session_prov) {
        return None;
    }
    let can_ask = !engine.no_operator && call.agent == AgentId::MAIN;
    let verdict = engine.standings.rules.provider_goes(
        &target_prov,
        &session_prov,
        &engine.limits.allowed_providers,
        can_ask,
    );
    if verdict == ProviderGoes::Send {
        return None;
    }
    let model = match &picked.choice.effort {
        Some(effort) => format!("{} · effort {effort}", picked.choice.id),
        None => picked.choice.id,
    };
    Some(CrossProvider {
        name: told.provider_display(&target_prov),
        id: target_prov,
        model,
        verdict,
    })
}

/// Allow the provider named by a cross-provider spawn for this session (#1125).
pub(super) fn allow_spawn_provider(engine: &mut Engine, call: &Call) {
    if let Some(cp) = cross_provider_spawn(engine, call) {
        engine.allow_provider(cp.id);
    }
}

/// Refusal line naming the allowed providers when a cross-provider spawn is refused.
pub(super) fn provider_refusal(engine: &Engine, provider_id: &str) -> String {
    let display = engine.children.as_ref().map_or_else(
        || provider_id.to_owned(),
        |t| t.provider_display(provider_id),
    );
    let allowed = engine.allowed_providers();
    let list = if allowed.is_empty() {
        "none".to_owned()
    } else {
        allowed.join(", ")
    };
    format!(
        "✗ refused: sending project content to {display} is not allowed here · allowed providers: {list}"
    )
}

/// The model a yes to such a box, or open, lets this spawn have.
pub(super) fn added(engine: &Engine, call: &Call) -> Option<String> {
    unlisted(engine, call).map(|model| model.id)
}

/// Put `call`'s unlisted model on the session's copy of the operator's list.
pub(super) fn list_model(engine: &mut Engine, call: &Call) {
    let Some(choice) = unlisted(engine, call) else {
        return;
    };
    if let Some(told) = engine.children.as_mut() {
        told.operator.push(Listed {
            id: choice.id,
            ..Listed::default()
        });
    }
}

/// Resolve a spawn call's model and enforce cross-provider refusals (#1125).
pub(super) fn pick_spawn_model(
    engine: &Engine,
    call: &Call,
    options: &spawn_args::Options,
    profile: Option<&crate::profile::Profile>,
    why: Option<String>,
) -> Result<Option<crate::children::Picked>, String> {
    if let Some(why) = why {
        return Err(format!("not started: {why}"));
    }
    let picked = engine.pick_model(options, profile, added(engine, call))?;
    if let Some(cp) =
        cross_provider_spawn(engine, call).filter(|cp| cp.verdict == ProviderGoes::Refuse)
    {
        return Err(provider_refusal(engine, &cp.id));
    }
    Ok(picked)
}

/// Populate approval-box detail fields for a cross-provider child spawn (#1125).
pub(super) fn fill_cross_provider_detail(
    engine: &Engine,
    call: &Call,
    detail: &mut crate::detail::Detail,
) {
    if let Some(cp) =
        cross_provider_spawn(engine, call).filter(|cp| cp.verdict == ProviderGoes::Ask)
    {
        detail.does = format!("send content of this project to {}", cp.name);
        detail.asks.push(format!(
            "{} would receive what this child reads: files of this project, command output, its task.",
            cp.name
        ));
        detail.without = format!("{} is not started, and you are told why", call.subject);
        detail.work_meta.send_provider = Some(crate::detail::SendProvider {
            id: cp.id,
            name: cp.name,
            model: cp.model,
            child: call.subject.clone(),
        });
    }
    super::bound::fill_spawn_detail(engine, call, detail);
}

/// Effects a `spawn` call must carry (unlisted model and/or cross-provider ask).
pub(super) fn spawn_wants(engine: &Engine, call: &Call) -> crate::wants::Wants {
    use crate::wants::{Act, At, Want, Wants};
    let mut must = Vec::new();
    if let Some(model) = unlisted(engine, call) {
        must.push(Want::new(Act::Spawn, At::Beyond, vec![model.id]));
    }
    if let Some(cp) =
        cross_provider_spawn(engine, call).filter(|cp| cp.verdict == ProviderGoes::Ask)
    {
        must.push(Want::new(
            Act::Spawn,
            At::Beyond,
            vec![format!("provider:{}", cp.id)],
        ));
    }
    if let Some(bound_want) = super::bound::spawn_bound_wants(call) {
        must.push(bound_want);
    }
    if must.is_empty() {
        Wants::one(Act::Spawn)
    } else {
        Wants::must(must)
    }
}

/// Push the `Word::Ask` authority statement for a cross-provider spawn (#1125).
pub(super) fn push_cross_provider_said(
    engine: &Engine,
    call: &Call,
    said: &mut Vec<writfold_core::native::authority::Said>,
) {
    use writfold_core::native::authority::{self, Act, Far, Name, Scope, Word};
    super::bound::push_bound_said(engine, call, said);
    let Some(cp) = cross_provider_spawn(engine, call).filter(|cp| cp.verdict == ProviderGoes::Ask)
    else {
        return;
    };
    let scope = Scope {
        act: Some(Act::Spawn),
        lo: Far::Beyond,
        hi: Far::Beyond,
        name: Name::Under(engine.names.numbers(&[format!("provider:{}", cp.id)])),
        call: None,
    };
    said.push(authority::own_file(Word::Ask, scope));
}

/// A response that failed or ended early is an uncertain turn.
pub(super) fn failed(
    engine: &mut Engine,
    agent: AgentId,
    reason: String,
    out: &mut Vec<crate::event::Command>,
) {
    if engine.phase(agent) != Some(crate::turn::Phase::Model) {
        return;
    }
    if agent != AgentId::MAIN {
        engine.broke.insert(agent, reason.clone());
    }
    engine.request_failed(agent, reason, out);
    engine.interrupt(agent, out);
}

/// What the box of an unlisted-model spawn says.
pub(super) fn model_row(engine: &Engine, call: &Call) -> Option<String> {
    let choice = unlisted(engine, call)?;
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
