//! Reading journal lines back (#470). A line that does not parse is not
//! guessed at: the reader says where the journal stops being readable.
use serde_json::Value;
use writfold_core::{extent::Lines, guard::Decision};
use writfold_harness::{
    did::Did,
    event::{Answer, Count, Event, ModelChoice, Wanted},
    id::{AgentId, CallId, Consult, RequestId},
    site::{Injection, Parts, Site, Verdict},
    tool::{Coverage, Outcome, Receipt, Status},
    turn::Ended,
};

/// One journal line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Applied(Event),
    /// A call was released: the line the manifest counts (#527).
    Released(writfold_harness::engine::report::Release),
    Intent {
        call: CallId,
        agent: AgentId,
        tool: String,
        subject: String,
    },
    Report(super::reporting::Sending),
    /// Where the session stood (#849).
    Stood(super::Stood),
    /// A call the journal left uncertain was reconciled to the receipt its
    /// gate filed (#456). No event changes: the call stays closed uncertain.
    Reconciled {
        call: CallId,
        receipt: String,
    },
}

pub(super) fn text(value: &Value, key: &str) -> Result<String, String> {
    (value[key].as_str())
        .map(str::to_owned)
        .ok_or_else(|| format!("no text {key:?}"))
}

pub(super) fn number(value: &Value, key: &str) -> Result<u64, String> {
    value[key]
        .as_u64()
        .ok_or_else(|| format!("no number {key:?}"))
}

fn agent(value: &Value, key: &str) -> Result<AgentId, String> {
    let id = number(value, key)?;
    Ok(AgentId(u32::try_from(id).map_err(|why| {
        format!("agent {id} out of range: {why}")
    })?))
}

fn optional(value: &Value, key: &str) -> Option<String> {
    value[key].as_str().map(str::to_owned)
}

fn decision(name: &str) -> Result<Decision, String> {
    Ok(match name {
        "pass" => Decision::Pass,
        "deny" => Decision::Deny,
        "ask" => Decision::Ask,
        other => return Err(format!("unknown decision {other:?}")),
    })
}

fn verdict(value: &Value) -> Result<Verdict, String> {
    let mut injected = Vec::new();
    for row in value["injected"].as_array().map_or(&[][..], Vec::as_slice) {
        injected.push(Injection {
            source: text(row, "source")?,
            text: text(row, "text")?,
            required: row["required"].as_bool().unwrap_or(false),
        });
    }
    Ok(Verdict {
        decision: decision(&text(value, "decision")?)?,
        reason: text(value, "reason")?,
        fix: optional(value, "fix"),
        injected,
        record: optional(value, "record"),
        parts: parts(&value["parts"]),
    })
}

fn parts(value: &Value) -> Option<Box<Parts>> {
    value.is_object().then(|| {
        Box::new(Parts {
            rule: optional(value, "rule"),
            owes: optional(value, "owes"),
            file: optional(value, "file"),
            deny: value["deny"].as_bool().unwrap_or(false),
            times: value["times"]
                .as_u64()
                .and_then(|times| u32::try_from(times).ok())
                .unwrap_or(0),
            carried: value["carried"].as_bool().unwrap_or(false),
            brought: (value["brought"].as_array().into_iter().flatten())
                .map(|one| one.as_str().map(str::to_owned))
                .collect(),
        })
    })
}

/// What the call did, in its own words.
fn did(value: &Value) -> Result<Vec<Did>, String> {
    let words = value.as_array().map(Vec::as_slice).unwrap_or_default();
    (words.iter())
        .map(|word| {
            (word.as_str().and_then(Did::parse)).ok_or_else(|| format!("unknown act {word}"))
        })
        .collect()
}

fn outcome(value: &Value) -> Result<Outcome, String> {
    let status = match text(value, "status")?.as_str() {
        "ok" => Status::Ok,
        "error" => Status::Error,
        "lost" => Status::Lost,
        other => return Err(format!("unknown status {other:?}")),
    };
    let coverage = match &value["coverage"] {
        Value::String(name) if name == "whole" => Coverage::Whole,
        Value::String(name) if name == "unknown" => Coverage::Unknown,
        other => Coverage::Partial {
            left: number(other, "partial")?,
        },
    };
    let lines = match &value["lines"] {
        Value::Null => None,
        at => Some(Lines {
            first: number(at, "first")?,
            returned: number(at, "returned")?,
            total: number(at, "total")?,
        }),
    };
    Ok(Outcome {
        status,
        text: text(value, "text")?,
        receipt: Receipt {
            record: optional(value, "record"),
            source: optional(value, "source"),
            coverage,
            lines,
        },
        did: did(&value["did"])?,
    })
}

fn site(name: &str) -> Result<Site, String> {
    (Site::ALL.into_iter())
        .find(|site| site.name() == name)
        .ok_or_else(|| format!("unknown site {name:?}"))
}

fn wanted(v: &Value) -> Result<Wanted, String> {
    Ok(Wanted {
        net: v.get("net").and_then(Value::as_bool).unwrap_or(false),
        tool: text(v, "tool")?,
        kind: crate::script::kind(&text(v, "kind")?)?,
        subject: text(v, "subject")?,
        args: text(v, "args")?,
        shows: super::shows::decode(v)?,
    })
}

fn event(body: &Value) -> Result<Event, String> {
    let (key, v) = (body.as_object())
        .and_then(|map| map.iter().next())
        .ok_or("an empty event")?;
    Ok(match key.as_str() {
        "tick" => Event::Tick {
            now_ms: v.as_u64().ok_or("a tick without time")?,
        },
        "prompt" => Event::Prompt {
            agent: agent(v, "agent")?,
            text: text(v, "text")?,
        },
        "verdict" => Event::Verdict {
            agent: agent(v, "agent")?,
            site: site(&text(v, "site")?)?,
            consult: Consult(number(v, "consult")?),
            call: v["call"].as_u64().map(CallId),
            verdict: verdict(&v["verdict"])?,
        },
        "text" => Event::ModelText {
            agent: agent(v, "agent")?,
            text: text(v, "text")?,
        },
        "call" => Event::ModelCall {
            agent: agent(v, "agent")?,
            tool: text(v, "tool")?,
            kind: crate::script::kind(&text(v, "kind")?)?,
            subject: text(v, "subject")?,
            args: text(v, "args")?,
        },
        "calls" => Event::ModelCalls {
            agent: agent(v, "agent")?,
            calls: (v["calls"].as_array())
                .ok_or("calls without a list")?
                .iter()
                .map(wanted)
                .collect::<Result<_, _>>()?,
        },
        "model_items" | "items_dropped" => super::released::replayed(key, v, agent(v, "agent")?)?,
        "usage" => Event::ModelUsage {
            agent: agent(v, "agent")?,
            used: super::released::used(v),
            stated: super::stated::read(v["arrived"].as_u64(), &v["stated"]).map(Box::new),
        },
        "failed" => Event::ModelFailed {
            agent: agent(v, "agent")?,
            reason: text(v, "reason")?,
        },
        "done" => Event::ModelDone {
            agent: agent(body, "done")?,
        },
        "output" => Event::ToolOutput {
            call: CallId(number(v, "call")?),
            chunk: text(v, "chunk")?,
        },
        "returned" => Event::ToolReturned {
            call: CallId(number(v, "call")?),
            outcome: outcome(&v["outcome"])?,
        },
        "interrupt" => Event::Interrupt {
            agent: agent(body, "interrupt")?,
        },
        "compact" => super::compaction::decode(key, v, AgentId::MAIN)?,
        "weighed" | "digested" | "cut" => super::compaction::decode(key, v, agent(v, "agent")?)?,
        "rewind" | "rewound" => rewind(key, v)?,
        "session_start" => Event::SessionStart,
        "configure" => Event::Configure(Box::new(super::setup::decode(v)?)),
        "profiles" => Event::Profiles(profiles(v)?),
        "children" => Event::Children(Box::new(super::children::decode(v)?)),
        "instructions" => Event::Instructions(super::told::decode(v)?),
        "session_end" => Event::SessionEnd { how: ended_of(v)? },
        "take_back" => Event::TakeBack,
        "operator_mail" => Event::OperatorMail {
            to: agent(v, "to")?,
            text: text(v, "text")?,
        },
        other => return operator(other, v)?.ok_or_else(|| format!("unknown event {other:?}")),
    })
}

/// The operator's decisions (#546), and the host's counts and seals.
fn operator(key: &str, v: &Value) -> Result<Option<Event>, String> {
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

/// Read one line.
pub fn line(raw: &str) -> Result<Line, String> {
    let value: Value = serde_json::from_str(raw).map_err(|why| why.to_string())?;
    if let Some(intent) = value.get("intent") {
        return Ok(Line::Intent {
            call: CallId(number(intent, "call")?),
            agent: agent(intent, "agent")?,
            tool: text(intent, "tool")?,
            subject: text(intent, "subject")?,
        });
    }
    if let Some(done) = value.get("reconciled") {
        return Ok(Line::Reconciled {
            call: CallId(number(done, "call")?),
            receipt: text(done, "receipt")?,
        });
    }
    if let Some(released) = value.get("released") {
        return super::released::decode(released).map(Line::Released);
    }
    if let Some(report) = value.get("report") {
        return super::reporting::decode(report).map(Line::Report);
    }
    if let Some(stood) = value.get("stood") {
        return super::Stood::decode(stood).map(Line::Stood);
    }
    event(&value["applied"]).map(Line::Applied)
}

/// What a cut came to, as the journal wrote it (#457).
/// A profile's `askable`: absent or null when it named none (#552).
fn asked(v: &Value) -> Result<Option<writfold_core::native::grants::Grants>, String> {
    let Some(list) = v.as_array() else {
        return Ok(None);
    };
    let names: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
    writfold_harness::profile::grants_named(names.iter().copied())
        .filter(|_| names.len() == list.len())
        .map(Some)
        .ok_or_else(|| "profile: an askable effect that does not exist".to_owned())
}

/// The profiles a session was told of (#531).
fn profiles(v: &Value) -> Result<Vec<writfold_harness::profile::Profile>, String> {
    let list = v.as_array().ok_or("profiles: not a list")?;
    list.iter()
        .map(|item| {
            let names = item["asks"].as_array().ok_or("profile: no asks")?;
            let names: Vec<&str> = names.iter().filter_map(Value::as_str).collect();
            let rows = item["rows"].as_array().ok_or("profile: no rows")?;
            let rows = rows
                .iter()
                .map(|row| match (row[0].as_str(), row[1].as_str()) {
                    (Some(source), Some(text)) => Ok((source.to_owned(), text.to_owned())),
                    _ => Err("profile: a row is not two strings".to_owned()),
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(writfold_harness::profile::Profile {
                id: text(item, "id")?,
                asks: writfold_harness::profile::grants_named(names.iter().copied())
                    .filter(|_| names.len() == item["asks"].as_array().map_or(0, Vec::len))
                    .ok_or("profile: an effect that does not exist")?,
                fuel: item["fuel"].as_u64(),
                own: item["own"].as_bool().ok_or("profile: no own")?,
                askable: asked(&item["askable"])?,
                model: item["model"].as_str().map(str::to_owned),
                effort: item["effort"].as_str().map(str::to_owned),
                rows: rows.into(),
            })
        })
        .collect()
}

fn rewind(key: &str, v: &Value) -> Result<Event, String> {
    let (agent, keep) = (agent(v, "agent")?, number(v, "keep")? as usize);
    if key == "rewind" {
        return Ok(Event::Rewind { agent, keep });
    }
    let done = v["done"].as_bool().ok_or("rewound has no done")?;
    Ok(Event::Rewound { agent, keep, done })
}

/// How the main turn ended, as the journal's word says it (#467).
fn ended_of(v: &Value) -> Result<Option<Ended>, String> {
    Ok(match v.as_str().ok_or("a session end without a reason")? {
        "settled" => Some(Ended::Settled),
        "unsettled" => Some(Ended::Unsettled),
        "declined" => Some(Ended::Declined),
        "held" => Some(Ended::Held),
        "interrupted" => Some(Ended::Interrupted),
        "other" => None,
        word => return Err(format!("an unknown session end {word:?}")),
    })
}
