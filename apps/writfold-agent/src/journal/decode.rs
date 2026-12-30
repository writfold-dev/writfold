//! Reading journal lines back (#470). A line that does not parse is not
//! guessed at: the reader says where the journal stops being readable.
use serde_json::Value;
use writfold_core::extent::Lines;
use writfold_harness::{
    did::Did,
    event::{Event, Named, Recorded, Wanted},
    id::{AgentId, CallId, Consult},
    site::{Injection, Origin, Parts, Ruling, Site, Verdict},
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
        args: String,
        /// The rights a mode held without asking (#1297); none on a line
        /// that held nothing so, or was written before.
        held: Vec<String>,
    },
    Report(super::reporting::Sending),
    /// Where the session stood (#849).
    Stood(super::Stood),
    /// What the model was given that no other line holds (#1587).
    Given(super::given::Given),
    /// A call the journal left uncertain was reconciled to the receipt its
    /// gate filed (#456). No event changes: the call stays closed uncertain.
    Reconciled {
        call: CallId,
        receipt: String,
    },
    /// The operator recorded the attempt of a call the journal left
    /// uncertain as failed (#1542): the call's uncertainty is over.
    Abandoned {
        call: CallId,
    },
    /// The main turn ended with no model request left of its allowance
    /// (#1581). No event changes: it says what the end before it was.
    OutOfRequests(u64),
    /// The session's goal was set or ended (#1600).
    Goal(crate::goal::Happened),
    /// The operator looked at what an uncertain call may have changed and
    /// cleared it (#1555).
    Cleared {
        call: CallId,
    },
    /// A multi-file change journaled before its first write (#1736).
    ChangeOpen(super::change::OpenChange),
    /// The closing line of a multi-file change (#1736).
    ChangeClosed {
        call: CallId,
    },
    /// Final fate of a calling program's inbox line (#1082).
    Fate(super::fate::Fate),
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

pub(super) fn agent(value: &Value, key: &str) -> Result<AgentId, String> {
    let id = number(value, key)?;
    Ok(AgentId(u32::try_from(id).map_err(|why| {
        format!("agent {id} out of range: {why}")
    })?))
}

pub(super) fn optional(value: &Value, key: &str) -> Option<String> {
    value[key].as_str().map(str::to_owned)
}

fn ruling(name: &str) -> Result<Ruling, String> {
    Ok(match name {
        "pass" => Ruling::Pass,
        "deny" => Ruling::Deny,
        "ask" => Ruling::Ask(Origin::Written),
        "ask_owed" => Ruling::Ask(Origin::Owed),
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
        decision: ruling(&text(value, "decision")?)?,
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

fn unread(v: &Value) -> Result<bool, String> {
    match v.get("unread") {
        None => Ok(false),
        Some(Value::Bool(mark)) => Ok(*mark),
        Some(_) => Err("a call's unread marker is not boolean".into()),
    }
}

pub(super) fn wanted(v: &Value) -> Result<Wanted, String> {
    let call = Named {
        tool: text(v, "tool")?,
        kind: crate::script::kind(&text(v, "kind")?)?,
        subject: text(v, "subject")?,
        args: text(v, "args")?,
    };
    let wants = super::wants::decode(v)?;
    let unread = unread(v)?;
    if unread && !matches!(&wants, Some(Err(why)) if !why.trim().is_empty()) {
        return Err("an unread call without a reason".into());
    }
    let recorded = Recorded {
        wants,
        unread,
        net: v.get("net").and_then(Value::as_bool).unwrap_or(false),
        shows: super::shows::decode(v)?,
        commit: super::planned::decode(v)?,
    };
    Ok(Wanted::recorded(call, recorded))
}

fn beside(v: &Value) -> Result<Event, String> {
    let ids = v["unasked"].as_array().ok_or("missing unasked sites")?;
    let unasked = ids
        .iter()
        .map(|id| id.as_u64().map(Consult).ok_or("bad consultation id"))
        .collect::<Result<_, _>>()?;
    Ok(Event::TickBeside {
        now_ms: number(v, "now_ms")?,
        unasked,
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
        "tick_beside" => beside(v)?,
        "prompt" => Event::Prompt {
            agent: agent(v, "agent")?,
            text: text(v, "text")?,
        },
        "attach" => Event::Attach(Box::new(super::released::attach(v)?)),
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
        // A single ModelCall has no place to keep a refusal.
        "call" if unread(v)? => return Err("an unread call outside a batch".into()),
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
        other => {
            return super::operator::operator(other, v)?
                .ok_or_else(|| format!("unknown event {other:?}"));
        }
    })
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
            args: optional(intent, "args").unwrap_or_default(),
            held: (intent["held"].as_array().into_iter().flatten())
                .filter_map(|right| right.as_str().map(str::to_owned))
                .collect(),
        });
    }
    if let Some(done) = value.get("reconciled") {
        return Ok(Line::Reconciled {
            call: CallId(number(done, "call")?),
            receipt: text(done, "receipt")?,
        });
    }
    if let Some(done) = value.get("abandoned") {
        return Ok(Line::Abandoned {
            call: CallId(number(done, "call")?),
        });
    }
    if let Some(done) = value.get("cleared") {
        // A line that does not say who answered is not one the host wrote.
        text(done, "by")?;
        return Ok(Line::Cleared {
            call: CallId(number(done, "call")?),
        });
    }
    if let Some(released) = value.get("released") {
        return super::released::decode(released).map(Line::Released);
    }
    if let Some(report) = value.get("report") {
        return super::reporting::decode(report).map(Line::Report);
    }
    if let Some(allowance) = value.get("out_of_requests") {
        let allowance = allowance.as_u64().ok_or("out_of_requests has no number")?;
        return Ok(Line::OutOfRequests(allowance));
    }
    if let Some(goal) = value.get("goal") {
        return super::goal::decode(goal).map(Line::Goal);
    }
    if let Some(stood) = value.get("stood") {
        return super::Stood::decode(stood).map(Line::Stood);
    }
    if let Some(given) = value.get("given") {
        return super::given::decode(given).map(Line::Given);
    }
    if let Some(open) = value.get("change_open") {
        return super::change::decode_open(open).map(Line::ChangeOpen);
    }
    if let Some(closed) = value.get("change_closed") {
        return super::change::decode_closed(closed).map(|call| Line::ChangeClosed { call });
    }
    if let Some(fate) = value.get("fate") {
        return super::fate::decode(fate).map(Line::Fate);
    }
    event(&value["applied"]).map(Line::Applied)
}

/// What a cut came to, as the journal wrote it (#457).
/// A profile's `askable`: absent or null when it named none (#552).
fn asked(v: &Value) -> Result<Option<Vec<writfold_core::native::authority::Act>>, String> {
    let Some(list) = v.as_array() else {
        return Ok(None);
    };
    let names: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
    writfold_harness::profile::acts_named(names.iter().copied())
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
                asks: writfold_harness::profile::acts_named(names.iter().copied())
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
