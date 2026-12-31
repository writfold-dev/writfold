//! Judging one look requested inside a `compose` script (#1864):
//! uses the exact same `authority::permit`, agent scope, standings, mode,
//! folder approvals, and operator ask flow as a direct model call, without
//! adding inherent methods to `Engine` or mutating batch state.
use super::Engine;
use crate::event::{Answer, Command, View};
use crate::id::{AgentId, CallId, RequestId};
use crate::site::Verdict;
use crate::standings::{Reach, reach_of, reaches_in};
use crate::tool::claim::Judge;
use crate::tool::{Allowed, Call};
use crate::wants::{Act, Want, Wants};
use writfold_core::guard::Decision;
use writfold_core::native::approval::{Mode, Standing};
use writfold_core::native::authority::{self, By, Effect, Permitted, Said};

/// Decision for one look requested inside `compose`.
#[derive(Debug)]
pub(crate) enum ComposeDecision {
    Allow(Allowed),
    Deny(String),
    Ask {
        request: RequestId,
        digest: String,
        rung: String,
        view: View,
        asked: Vec<Effect>,
    },
}

/// Judge one look (`read`, `search`, or read-only `kb`) requested by `compose`
/// under `agent`'s own scope, standings, mode, and policy.
pub(crate) fn judge_look(
    engine: &mut Engine,
    (agent, parent): (AgentId, CallId),
    call: &Call,
    wants: &Wants,
    policy: &Verdict,
) -> ComposeDecision {
    if policy.decision == Decision::Deny {
        return ComposeDecision::Deny(policy.reason.clone());
    }
    let ruled = policy.decision == Decision::Ask;
    let musts = engine.musts(call, wants);
    let said = compose_said(engine, call, wants, ruled, &[]);
    let (must, would) = compose_effects(engine, call, &musts, wants);
    let permitted = authority::permit(&said, &must, &would, !engine.no_operator, true);
    match permitted.word {
        Decision::Pass => {
            let allowed = compose_allowed(engine, call, wants, &musts, &permitted, said, false);
            ComposeDecision::Allow(allowed)
        }
        Decision::Deny => ComposeDecision::Deny(compose_refusal(call, &musts, &permitted)),
        Decision::Ask => compose_ask(
            engine,
            (agent, parent),
            call,
            (&musts, &permitted),
            (ruled, policy),
        ),
    }
}

/// Apply the operator's answer to an ask raised during a `compose` look.
pub(crate) fn answer_ask(
    engine: &mut Engine,
    call: &Call,
    wants: &Wants,
    asked: &[Effect],
    (answer, folders, said_words): (Answer, bool, Option<&str>),
    out: &mut Vec<Command>,
) -> Result<Allowed, String> {
    if answer == Answer::Refuse {
        let reason = match said_words.filter(|text| !text.trim().is_empty()) {
            Some(text) => {
                format!("the operator refused it and said: {text:?} (the operator's words)")
            }
            None => "the operator refused it".to_owned(),
        };
        return Err(reason);
    }
    if folders {
        engine.keep(call, out);
    }
    let musts = engine.musts(call, wants);
    let said = compose_said(engine, call, wants, false, asked);
    let (must, would) = compose_effects(engine, call, &musts, wants);
    let permitted = authority::permit(&said, &must, &would, !engine.no_operator, true);
    match permitted.word {
        Decision::Pass => Ok(compose_allowed(
            engine, call, wants, &musts, &permitted, said, true,
        )),
        _ => Err(compose_refusal(call, &musts, &permitted)),
    }
}

fn compose_effects(
    engine: &Engine,
    call: &Call,
    musts: &[Want],
    wants: &Wants,
) -> (Vec<Effect>, Vec<Effect>) {
    let made = |want: &Want| want.effect(&engine.names, call.id.0);
    let must = musts.iter().map(made).collect();
    let would = wants.would.iter().map(made).collect();
    (must, would)
}

fn compose_said(
    engine: &Engine,
    call: &Call,
    wants: &Wants,
    ruled: bool,
    answered: &[Effect],
) -> Vec<Said> {
    let mut said = engine.authority_of(call.agent);
    if ruled {
        said.push(authority::rule(0, false, call.id.0));
    }
    if !ruled && engine.stands(Reach::Folders) == Standing::Ask && engine.folders_covered(call) {
        let lacks = engine.lacks(call.agent);
        for want in &wants.must {
            let eff = want.effect(&engine.names, call.id.0);
            if lacks.iter().all(|(act, _)| *act != want.act)
                && reach_of(want) == Some(Reach::Folders)
                && eff.act == Act::Read
                && let Some(ans) = authority::answer(call.id.0, &eff, None)
            {
                said.push(ans);
            }
        }
    }
    for eff in answered {
        if let Some(ans) = authority::answer(call.id.0, eff, None) {
            said.push(ans);
        }
    }
    said
}

fn compose_allowed(
    engine: &Engine,
    call: &Call,
    wants: &Wants,
    musts: &[Want],
    permitted: &Permitted,
    said: Vec<Said>,
    answered: bool,
) -> Allowed {
    let mut allowed = Allowed {
        held: Vec::new(),
        dropped: Vec::new(),
        may_write: engine.may_write(call.agent),
        answered,
        open: engine.mode() == Mode::Open,
        unasked: Vec::new(),
        judge: Judge {
            said,
            present: !engine.no_operator,
            declared: [wants.must.clone(), wants.would.clone()].concat(),
            names: engine.names.clone(),
            again: None,
        },
    };
    for named in &permitted.held {
        let list = if named.would { &wants.would } else { musts };
        let Some(want) = list.get(named.at) else {
            continue;
        };
        if let (By::Mode(mode), Some(reach)) = (named.by, reach_of(want).map(Reach::name))
            && !allowed.unasked.contains(&(mode, reach))
        {
            allowed.unasked.push((mode, reach));
        }
        allowed.held.push(want.clone());
    }
    allowed
}

fn compose_refusal(call: &Call, musts: &[Want], permitted: &Permitted) -> String {
    let target = permitted
        .refused
        .as_ref()
        .and_then(|r| musts.get(r.at))
        .and_then(reach_of)
        .map_or("this look", Reach::words);
    format!(
        "refused: {} {} is not permitted ({target})",
        call.tool, call.subject
    )
}

fn compose_ask(
    engine: &mut Engine,
    (agent, parent): (AgentId, CallId),
    call: &Call,
    (musts, permitted): (&[Want], &Permitted),
    (ruled, policy): (bool, &Verdict),
) -> ComposeDecision {
    let asked: Vec<Effect> = permitted
        .asks
        .iter()
        .filter_map(|at| musts.get(*at))
        .map(|want| want.effect(&engine.names, call.id.0))
        .collect();
    let lacks = engine.lacks(agent);
    for eff in &asked {
        if lacks.iter().any(|(act, _)| *act == eff.act) && !engine.named(agent, eff.act) {
            return ComposeDecision::Deny(format!(
                "refused: this agent was not given permission for {} {}",
                call.tool, call.subject
            ));
        }
    }
    if engine.no_operator {
        return ComposeDecision::Deny(
            "it needs the operator's approval and there is no operator".into(),
        );
    }
    let reaches = reaches_in(musts);
    let digest = engine.digest.of(call);
    let mut detail = crate::detail::of_reaching(call, digest.clone(), &reaches);
    if ruled && !policy.reason.is_empty() {
        detail.asks.push(policy.reason.clone());
    }
    let rung = detail.rung.clone();
    engine.next_request = engine.next_request.saturating_add(1);
    let request = RequestId(engine.next_request);
    let view = View::Asked {
        request,
        agent,
        call: parent,
        place: 0,
        tool: call.tool.clone(),
        subject: call.subject.clone(),
        argv: None,
        question: None,
        detail: Box::new(detail),
    };
    ComposeDecision::Ask {
        request,
        digest,
        rung,
        view,
        asked,
    }
}
