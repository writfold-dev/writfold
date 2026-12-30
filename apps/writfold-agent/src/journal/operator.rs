//! The operator's own events in a journal line (#546), and the host's counts
//! and seals.
use super::decode::{agent, number, optional, text};
use serde_json::Value;
use writfold_harness::{
    event::{Answer, Count, Event, ModelChoice},
    id::{AgentId, CallId, RequestId},
};

fn of_call(v: &Value) -> Result<(AgentId, CallId), String> {
    let agent = v["agent"].as_u64().and_then(|n| u32::try_from(n).ok());
    Ok((
        AgentId(agent.ok_or("a row of a call without its agent")?),
        CallId(
            v["call"]
                .as_u64()
                .ok_or("a row of a call without its call")?,
        ),
    ))
}

fn owed_renewed(v: &Value) -> Result<Event, String> {
    let met = v["met"]
        .as_array()
        .ok_or("an owed_renewed without its met list")?
        .iter()
        .map(|flag| flag.as_bool().ok_or("a non-bool in owed_renewed.met"))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Event::OwedRenewed {
        agent: agent(v, "agent")?,
        met,
    })
}

fn operator_mail(v: &Value) -> Result<Event, String> {
    Ok(Event::OperatorMail {
        from: match v.get("from").and_then(Value::as_str) {
            Some("program") => writfold_harness::bus::Sender::Program,
            _ => writfold_harness::bus::Sender::Operator,
        },
        id: optional(v, "id"),
        to: agent(v, "to")?,
        text: text(v, "text")?,
    })
}

/// The operator's decisions (#546), and the host's counts and seals.
pub(super) fn operator(key: &str, v: &Value) -> Result<Option<Event>, String> {
    Ok(Some(match key {
        "counted" => Event::Counted {
            agent: agent(v, "agent")?,
            tally: super::released::tally_of(&v["tally"])?,
        },
        "sealed" => Event::Sealed {
            agent: agent(v, "agent")?,
            note: v["note"].as_str().unwrap_or_default().to_owned(),
        },
        "operator_answer" => Event::OperatorAnswer {
            request: RequestId(number(v, "request")?),
            answer: match text(v, "answer")?.as_str() {
                "once" => Answer::Once,
                "session" => Answer::Session,
                "refuse" => Answer::Refuse,
                other => return Err(format!("unknown answer {other:?}")),
            },
            words: usize::try_from(number(v, "words")?).map_err(|why| why.to_string())?,
            said: optional(v, "said"),
            folders: v.get("folders").and_then(Value::as_bool).unwrap_or(false),
            digest: text(v, "digest")?,
        },
        "operator_chose" => Event::OperatorChose {
            request: RequestId(number(v, "request")?),
            choice: choice(v.get("choice").ok_or("a choice without its answer")?)?,
        },
        "way_out" => Event::WayOut {
            question: writfold_harness::question::Question::parse(
                &text(v, "text")?,
                &text(v, "args")?,
            )
            .ok_or("a way out whose question does not parse")?,
        },
        "loaded" => Event::Loaded {
            skill: text(v, "skill")?,
            text: text(v, "text")?,
        },
        "settled" => Event::Settled {
            text: v.as_str().ok_or("a settled without its text")?.to_owned(),
        },
        "allow_open" => Event::AllowOpen {
            keep: v.as_bool().ok_or("an allow_open without keep")?,
        },
        "mode" => Event::Mode(
            (v.as_str().and_then(super::codec::mode_of))
                .ok_or_else(|| format!("unknown mode {:?}", v.as_str()))?,
        ),
        "revoke" => Event::Revoke {
            approval: v.as_u64().ok_or("a revoke without an approval")?,
        },
        "starting" => of_call(v).map(|(agent, call)| Event::Starting { agent, call })?,
        "owed_renewed" => owed_renewed(v)?,
        "list_approvals" => Event::ListApprovals,
        "show_modes" => Event::ShowModes,
        "work" => Event::Work(super::work::decode(v)?),
        "uncertain" => Event::Uncertain(uncertain(v)?),
        "model" => Event::Model(ModelChoice {
            id: text(v, "id")?,
            effort: v["effort"].as_str().map(str::to_owned),
        }),
        "auth_changed" => Event::AuthChanged {
            mode: match v.as_str() {
                Some("api_key") => writfold_harness::event::AuthMode::ApiKey,
                Some("chatgpt") => writfold_harness::event::AuthMode::Chatgpt,
                Some("none") => writfold_harness::event::AuthMode::SignedOut,
                other => return Err(format!("unknown auth mode {other:?}")),
            },
        },
        "resumed" => Event::Resumed,
        "goal_step" => goal_step(v)?,
        "task_step" => super::tasks::decode(v)?,
        "take_back" => Event::TakeBack,
        "operator_mail" => operator_mail(v)?,
        _ => return Ok(None),
    }))
}

/// An answer to a question (#549).
fn choice(v: &Value) -> Result<writfold_harness::question::Choice, String> {
    use writfold_harness::question::Choice;
    if let Some(picks) = v.get("picks").and_then(Value::as_array) {
        let picks = picks
            .iter()
            .map(|pick| {
                let number = pick.as_u64().ok_or("a pick that is not a number")?;
                usize::try_from(number).map_err(|why| why.to_string())
            })
            .collect::<Result<Vec<_>, String>>()?;
        return Ok(Choice::Picks(picks));
    }
    if let Some(typed) = v.get("typed").and_then(Value::as_str) {
        return Ok(Choice::Typed(typed.to_owned()));
    }
    if v.get("dismissed").is_some() {
        return Ok(Choice::Dismissed);
    }
    Err("a choice that is neither picks, typed nor dismissed".to_owned())
}

/// What became of the count of uncertain calls: a word, or the receipt a
/// resume found for one of them (#1541).
fn uncertain(v: &Value) -> Result<Count, String> {
    Ok(match v.as_bool() {
        Some(true) => Count::Dismissed,
        Some(false) => Count::Carried,
        None => Count::Filed {
            call: writfold_harness::id::CallId(
                v["call"]
                    .as_u64()
                    .ok_or("an uncertain count without its word")?,
            ),
            what: text(v, "what")?,
            receipt: text(v, "receipt")?,
        },
    })
}

fn goal_step(v: &Value) -> Result<Event, String> {
    use writfold_core::guard::Fact;
    use writfold_core::native::goal::{Event as G, Evidence, Who};
    let who = match v["who"].as_str() {
        Some("operator") => Who::Operator,
        Some("model") => Who::Model,
        Some("child") => Who::Child,
        Some("host") => Who::Host,
        Some("file") => Who::File,
        other => return Err(format!("unknown goal actor {other:?}")),
    };
    let ev = &v["event"];
    let event = match ev["kind"].as_str() {
        Some("set") => G::Set {
            check: ev["check"].as_u64(),
            requests: ev["requests"].as_u64().ok_or("goal set missing requests")?,
            stops: ev["stops"].as_u64().ok_or("goal set missing stops")?,
        },
        Some("more") => G::More(ev["n"].as_u64().ok_or("goal more missing n")?),
        Some("finish") => G::Finish {
            reached: ev["reached"].as_bool().unwrap_or(false),
        },
        Some("prompt") => G::Prompt,
        Some("answer") => G::Answer {
            yes: ev["yes"].as_bool().unwrap_or(false),
        },
        Some("settle") => G::Settle(ev["n"].as_u64().ok_or("goal settle missing n")?),
        Some("witness") => G::Witness(Evidence {
            fact: match ev["fact"].as_str() {
                Some("met") => Fact::Met,
                Some("unmet") => Fact::Unmet,
                _ => Fact::Unknown,
            },
            fresh: ev["fresh"].as_bool().unwrap_or(false),
        }),
        Some("claim") => G::Claim,
        Some("resume") => G::Resume,
        other => return Err(format!("unknown goal event {other:?}")),
    };
    Ok(Event::Goal { who, event })
}
