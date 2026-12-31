//! Reading journal lines back (#470, #1406, #920, #1514).
use super::decode_host::{decode_host_line, profiles};
use serde_json::Value;
use std::collections::BTreeMap;
use writfold_harness::{
    event::{Event, Named, Recorded, Wanted},
    id::{AgentId, CallId, Consult, RequestId},
    site::{Injection, Origin, Parts, Ruling, Site, Verdict},
    tool::ResultClass,
    turn::Ended,
};

/// Envelope metadata carried beside one decoded journal line (#1406, #920, #1514).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LineMeta {
    pub seq: Option<u64>,
    pub at: Option<u64>,
    pub class: Option<ResultClass>,
    pub contract: Option<u64>,
}

/// One decoded line together with its envelope metadata.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParsedLine {
    pub line: Line,
    pub meta: LineMeta,
}

/// Why one journal line could not be decoded.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DecodeError {
    Damaged(String),
    MustUnderstand { kind: String, required: Option<u64> },
}

/// One journal line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Applied(Event),
    Released(writfold_harness::engine::report::Release),
    Intent {
        call: CallId,
        agent: AgentId,
        tool: String,
        subject: String,
        args: String,
        held: Vec<String>,
    },
    Report(super::reporting::Sending),
    Stood(super::Stood),
    Given(super::given::Given),
    Reconciled {
        call: CallId,
        receipt: String,
    },
    Abandoned {
        call: CallId,
    },
    OutOfRequests(u64),
    Goal(crate::goal::Happened),
    Cleared {
        call: CallId,
    },
    ChangeOpen(super::change::OpenChange),
    ChangeClosed {
        call: CallId,
    },
    Fate(super::fate::Fate),
    Asked {
        request: RequestId,
        agent: AgentId,
        call: CallId,
        right: String,
    },
    PictureSent(super::picture::PictureSent),
    PictureSettled(super::picture::PictureSettled),
    PictureLeft(super::picture::PictureLeft),
    TextWithheld(super::withhold::TextWithheld),
    ComposeLook(super::compose::ComposeLookLine),
    External(super::external::External),
    Unknown {
        kind: String,
    },
}

const ENVELOPE_KEYS: [&str; 6] = [
    "seq",
    "at",
    "contract",
    "requires_contract",
    "must_understand",
    "id",
];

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

enum EventDecoded {
    Known(Event, Option<ResultClass>),
    Unknown(String),
}

fn decode_event(
    body: &Value,
    chunks: &mut BTreeMap<CallId, String>,
) -> Result<EventDecoded, String> {
    let (key, v) = (body.as_object())
        .and_then(|map| map.iter().next())
        .ok_or("an empty event")?;
    if key == "returned" {
        let call = CallId(number(v, "call")?);
        let class = v
            .get("class")
            .and_then(Value::as_str)
            .and_then(ResultClass::from_word);
        let out = super::outcome::decode_outcome(call, &v["outcome"], chunks)?;
        return Ok(EventDecoded::Known(
            Event::ToolReturned { call, outcome: out },
            class,
        ));
    }
    let ev = match key.as_str() {
        "tick" => Event::Tick {
            now_ms: v.as_u64().ok_or("a tick without time")?,
        },
        "tick_beside" => beside(v)?,
        "prompt" => Event::Prompt {
            agent: agent(v, "agent")?,
            text: text(v, "text")?,
            blocks: super::decode_host::decode_paste_blocks(v)?,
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
        other => return decode_event_tail(other, body, v),
    };
    Ok(EventDecoded::Known(ev, None))
}

fn decode_event_tail(key: &str, body: &Value, v: &Value) -> Result<EventDecoded, String> {
    let ev = match key {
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
        other => match super::operator::operator(other, v)? {
            Some(ev) => ev,
            None => return Ok(EventDecoded::Unknown(format!("applied.{other}"))),
        },
    };
    Ok(EventDecoded::Known(ev, None))
}

/// Read one line together with envelope metadata, reconstructing single-stored
/// `returned` text from `chunks` when `chunks_digest` is present.
pub fn line_with_chunks(
    raw: &str,
    chunks: &mut BTreeMap<CallId, String>,
) -> Result<ParsedLine, DecodeError> {
    let value: Value =
        serde_json::from_str(raw).map_err(|why| DecodeError::Damaged(why.to_string()))?;
    let map = value
        .as_object()
        .ok_or_else(|| DecodeError::Damaged("journal line is not a JSON object".to_owned()))?;
    let must_understand = value
        .get("must_understand")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let required = value
        .get("requires_contract")
        .or_else(|| value.get("contract"))
        .and_then(Value::as_u64);
    let mut meta = LineMeta {
        seq: value.get("seq").and_then(Value::as_u64),
        at: value
            .get("at")
            .and_then(Value::as_str)
            .and_then(super::time::parse_utc),
        class: None,
        contract: value.get("contract").and_then(Value::as_u64),
    };
    if let Some((line, class)) = decode_host_line(&value).map_err(DecodeError::Damaged)? {
        meta.class = class;
        return Ok(ParsedLine { line, meta });
    }
    if let Some(applied) = value.get("applied") {
        return match decode_event(applied, chunks).map_err(DecodeError::Damaged)? {
            EventDecoded::Known(ev, class) => {
                meta.class = class;
                Ok(ParsedLine {
                    line: Line::Applied(ev),
                    meta,
                })
            }
            EventDecoded::Unknown(kind) if must_understand => {
                Err(DecodeError::MustUnderstand { kind, required })
            }
            EventDecoded::Unknown(kind) => Ok(ParsedLine {
                line: Line::Unknown { kind },
                meta,
            }),
        };
    }
    let unknown_key = map
        .keys()
        .find(|key| !ENVELOPE_KEYS.contains(&key.as_str()))
        .cloned()
        .ok_or_else(|| DecodeError::Damaged("empty journal line".to_owned()))?;
    if must_understand {
        return Err(DecodeError::MustUnderstand {
            kind: unknown_key,
            required,
        });
    }
    Ok(ParsedLine {
        line: Line::Unknown { kind: unknown_key },
        meta,
    })
}

/// Read one line without streaming chunk context.
#[cfg(test)]
pub fn line(raw: &str) -> Result<Line, String> {
    let mut chunks = BTreeMap::new();
    line_with_chunks(raw, &mut chunks)
        .map(|parsed| parsed.line)
        .map_err(|err| match err {
            DecodeError::Damaged(why) => why,
            DecodeError::MustUnderstand { kind, required } => match required {
                Some(n) => format!("unknown line {kind:?} requires journal contract {n}"),
                None => format!("unknown line {kind:?} requires a newer journal contract"),
            },
        })
}

fn rewind(key: &str, v: &Value) -> Result<Event, String> {
    let (agent, keep) = (agent(v, "agent")?, number(v, "keep")? as usize);
    if key == "rewind" {
        return Ok(Event::Rewind { agent, keep });
    }
    let done = v["done"].as_bool().ok_or("rewound has no done")?;
    Ok(Event::Rewound { agent, keep, done })
}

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
