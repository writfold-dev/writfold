//! Free-function bridge between [`super::super::OpenAi`] and picture lifecycle
//! helpers so `OpenAi` stays within its method and SLOC budgets (#1593).
use super::{Prepared, prepare, recover_agent, settle_answered, settle_failed};
use crate::pictures::{Pictures, Recovered};
use crate::provider::{OpenAi, Sent};
use writfold_core::native::picture::Fault;
use writfold_harness::{event::Released, id::AgentId, port::ModelStep, tool::TakenOut};

/// Share the session picture store with `openai` (#1593).
pub(crate) fn set_pictures(openai: &mut OpenAi, pictures: Pictures) {
    pictures.set_default_model(&openai.model);
    for (agent, choice) in &openai.routing.children {
        pictures.set_model(*agent, &choice.id);
    }
    openai.tape = openai.tape.clone().with_pictures(pictures.clone());
    openai.pictures = pictures;
}

/// Reconcile recalled pictures against the recovered journal lines and store (#1593).
pub(crate) fn recover_pictures(
    openai: &mut OpenAi,
    recovered: &Recovered,
) -> Vec<(AgentId, TakenOut)> {
    let mut notices = Vec::new();
    for agent in openai.history.agents() {
        let mut pics = openai.history.pictures_mut(agent);
        if pics.is_empty() {
            continue;
        }
        for taken in recover_agent(agent, &mut pics, recovered, &openai.pictures) {
            notices.push((agent, taken));
        }
    }
    notices
}

/// Settle pictures after one response finishes in `reply.rs`.
pub(in crate::provider) fn settle_openai(
    openai: &mut OpenAi,
    agent: AgentId,
    steps: &[ModelStep],
) -> Option<TakenOut> {
    let (fault, status) = openai.sent.get(&agent)?.last_fault;
    let answered = !steps.iter().any(|s| matches!(s, ModelStep::Failed(_)));
    if answered {
        let prepared = &openai.sent.get(&agent)?.prepared;
        settle_answered(agent, prepared, &openai.pictures);
        return None;
    }
    let fault = fault.unwrap_or(Fault::Other);
    let prepared = std::mem::take(&mut openai.sent.get_mut(&agent)?.prepared);
    let mut pics = openai.history.pictures_mut(agent);
    settle_failed(agent, &prepared, fault, status, &mut pics, &openai.pictures)
}

/// The bytes of `agent`'s request: assembled earlier for the site, else built now.
pub(in crate::provider) fn take_request(
    openai: &mut OpenAi,
    agent: AgentId,
    released: &[Released],
) -> String {
    if let Some(body) = openai.pending.remove(&agent) {
        return body;
    }
    build_request(openai, agent, released)
}

/// Stage `released`, prepare pictures (verify/shed/`picture_sent`), and render request bytes.
pub(in crate::provider) fn build_request(
    openai: &mut OpenAi,
    agent: AgentId,
    released: &[Released],
) -> String {
    openai.history.release(agent, released);
    openai.settle_plan();
    let owner = openai.drop_foreign(agent);
    let now = std::time::Instant::now();
    let after = openai
        .asked
        .get(&agent)
        .map(|(then, _)| now.duration_since(*then).as_secs());
    openai.asked.insert(agent, (now, after));
    let (model_ref, effort) = openai.named(agent);
    let model = model_ref.to_owned();
    let bare = effort.is_none();
    let takes = crate::providers::models::takes(&model);
    let prepared = {
        let mut pics = openai.history.pictures_mut(agent);
        if pics.is_empty() {
            openai.pictures.clear_fresh(agent);
            Prepared {
                model: model.clone(),
                ..Prepared::default()
            }
        } else {
            prepare(agent, &model, takes, &mut pics, &openai.pictures)
        }
    };
    let provider = openai.provider_of(agent).to_owned();
    let (wire, keeps) = openai.wire_for(agent);
    let sent = Sent {
        provider,
        model,
        bare,
        plan: openai.plan,
        wire,
        keeps,
        owner,
        prepared,
        last_fault: (None, None),
    };
    openai.sent.insert(agent, sent);
    request_body(openai, agent)
}

/// Render the JSON request body for `agent`'s conversation as it stands.
pub(in crate::provider) fn request_body(openai: &OpenAi, agent: AgentId) -> String {
    let (wire, _) = openai.wire_for(agent);
    if wire == crate::providers::Wire::Chat {
        return crate::provider::wire::chat::request::body(openai, agent);
    }
    let brief_row = openai.brief_for(agent);
    let brief = brief_row
        .iter()
        .map(|row| serde_json::json!({"role": "developer", "content": row}));
    let (model, effort) = openai.named(agent);
    let takes = crate::providers::models::takes(model);
    let empty = std::collections::BTreeMap::new();
    let bytes = openai
        .sent
        .get(&agent)
        .map_or(&empty, |sent| &sent.prepared.bytes);
    let owner = openai.sent.get(&agent).and_then(|s| s.owner.as_ref());
    let plan = openai.sent.get(&agent).map_or(openai.plan, |s| s.plan);
    let input: Vec<serde_json::Value> = brief
        .chain(openai.history.wire_with_owner(agent, takes, bytes, owner))
        .map(|wire| {
            if plan {
                crate::provider::plan::item(wire)
            } else {
                wire
            }
        })
        .collect();
    let tools = openai.listing.offered(agent, plan);
    let instructions = if openai.listing.grants.contains_key(&agent) {
        crate::provider::brief::CHILD_INSTRUCTIONS
    } else {
        crate::provider::brief::INSTRUCTIONS
    };
    let mut body = serde_json::json!({
        "model": model,
        "instructions": instructions,
        "input": input,
        "tools": tools,
        "parallel_tool_calls": true,
        "stream": true,
        "store": false
    });
    if let Some(effort) = effort {
        body["reasoning"] = serde_json::json!({"effort": effort});
    }
    body.to_string()
}

pub(super) fn shed_room(
    agent: AgentId,
    drop_n: usize,
    live_indices: &[usize],
    pics: &mut [&mut super::HeldPic],
    store: &Pictures,
    out: &mut Prepared,
) {
    if drop_n == 0 {
        return;
    }
    for &idx in live_indices.iter().take(drop_n) {
        let pic = &mut pics[idx];
        pic.standing = writfold_core::native::picture::Standing::Left(
            writfold_core::native::picture::Why::Room,
        );
        if let Err(why) = store.log_left(&crate::journal::picture::PictureLeft {
            agent,
            call: pic.call,
            digest: pic.meta.digest.clone(),
            request: 0,
            why: writfold_core::native::picture::Why::Room,
            status: None,
            model: None,
        }) {
            out.journal_error.get_or_insert(why);
        }
    }
    let kept = live_indices.len().saturating_sub(drop_n);
    out.notices.push(TakenOut {
        why: writfold_core::native::picture::Why::Room,
        status: None,
        paths: Vec::new(),
        count: drop_n,
        kept,
        resent: false,
    });
}

pub(super) fn record_carried_and_sent(
    agent: AgentId,
    model: &str,
    kept_indices: &[usize],
    pics: &[&mut super::HeldPic],
    store: &Pictures,
    out: &mut Prepared,
) {
    let mut unaccepted = Vec::new();
    let mut seen_unacc = std::collections::BTreeSet::new();
    for &idx in kept_indices {
        let pic = &pics[idx];
        out.carried
            .push((pic.call, pic.meta.digest.clone(), pic.meta.path.clone()));
        if !store.is_accepted(&pic.meta.digest, model) && seen_unacc.insert(pic.meta.digest.clone())
        {
            unaccepted.push(pic.meta.digest.clone());
        }
    }
    if !unaccepted.is_empty() && out.journal_error.is_none() {
        let req = store.next_request_id();
        match store.log_sent(&crate::journal::picture::PictureSent {
            agent,
            request: req,
            model: model.to_owned(),
            digests: unaccepted,
        }) {
            Ok(()) => out.sent_req = Some(req),
            Err(why) => out.journal_error = Some(why),
        }
    }
}
