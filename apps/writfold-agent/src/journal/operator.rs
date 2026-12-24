//! The operator's own events in a journal line (#546), and the host's counts
//! and seals.
use super::decode::{agent, number, optional, text};
use serde_json::Value;
use writfold_harness::{
    event::{Answer, Count, Event, ModelChoice},
    id::RequestId,
};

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
        "mode" => Event::Mode(match v.as_str() {
            Some("auto") => writfold_harness::event::Mode::Auto,
            Some("confirm") => writfold_harness::event::Mode::Confirm,
            Some("flow") => writfold_harness::event::Mode::Flow,
            Some("open") => writfold_harness::event::Mode::Open,
            other => return Err(format!("unknown mode {other:?}")),
        }),
        "revoke" => Event::Revoke {
            approval: v.as_u64().ok_or("a revoke without an approval")?,
        },
        "list_approvals" => Event::ListApprovals,
        "uncertain" => Event::Uncertain(match v.as_bool() {
            Some(true) => Count::Dismissed,
            Some(false) => Count::Carried,
            None => return Err("an uncertain count without its word".to_owned()),
        }),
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
        "take_back" => Event::TakeBack,
        "operator_mail" => Event::OperatorMail {
            to: agent(v, "to")?,
            text: text(v, "text")?,
        },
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
