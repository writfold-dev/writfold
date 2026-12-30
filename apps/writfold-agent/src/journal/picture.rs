//! Journal lines for pictures carried in model requests (#1593):
//! - `picture_sent` (fsynced before the request)
//! - `picture_settled` (appended when the request ends)
//! - `picture_left` (fsynced before the next request)
use super::decode::{agent, number, optional, text};
use serde_json::{Value, json};
use writfold_core::native::picture::{Kind, Why};
use writfold_harness::{
    id::{AgentId, CallId},
    tool::Picture,
};

/// How a request carrying unaccepted pictures ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SettledEnd {
    Answered,
    Unsent,
    Unjudged,
    Stopped,
    Refused,
    Failed,
}

impl SettledEnd {
    pub fn word(self) -> &'static str {
        match self {
            SettledEnd::Answered => "answered",
            SettledEnd::Unsent => "unsent",
            SettledEnd::Unjudged => "unjudged",
            SettledEnd::Stopped => "stopped",
            SettledEnd::Refused => "refused",
            SettledEnd::Failed => "failed",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "answered" => SettledEnd::Answered,
            "unsent" => SettledEnd::Unsent,
            "unjudged" => SettledEnd::Unjudged,
            "stopped" => SettledEnd::Stopped,
            "refused" => SettledEnd::Refused,
            "failed" => SettledEnd::Failed,
            _ => return None,
        })
    }
}

/// `picture_sent`: synced before a request that carries unaccepted pictures.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PictureSent {
    pub agent: AgentId,
    pub request: u64,
    pub model: String,
    pub digests: Vec<String>,
}

/// `picture_settled`: appended when that request ends.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PictureSettled {
    pub agent: AgentId,
    pub request: u64,
    pub end: SettledEnd,
}

/// `picture_left`: synced before the next request when a picture leaves for good.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PictureLeft {
    pub agent: AgentId,
    pub call: CallId,
    pub digest: String,
    pub request: u64,
    pub why: Why,
    pub status: Option<u16>,
    pub model: Option<String>,
}

pub fn why_word(why: Why) -> &'static str {
    match why {
        Why::Model => "model",
        Why::Summary => "summary",
        Why::Refused => "refused",
        Why::Failed => "failed",
        Why::Unknown => "unknown",
        Why::Room => "room",
        Why::Missing => "missing",
    }
}

pub fn parse_why(word: &str) -> Option<Why> {
    Some(match word {
        "model" => Why::Model,
        "summary" => Why::Summary,
        "refused" => Why::Refused,
        "failed" => Why::Failed,
        "unknown" => Why::Unknown,
        "room" => Why::Room,
        "missing" => Why::Missing,
        _ => return None,
    })
}

pub fn encode_sent(line: &PictureSent) -> Value {
    json!({
        "picture_sent": {
            "agent": line.agent.0,
            "request": line.request,
            "model": line.model,
            "digests": line.digests,
        }
    })
}

pub fn decode_sent(v: &Value) -> Result<PictureSent, String> {
    let digests = v["digests"]
        .as_array()
        .ok_or("picture_sent: missing digests")?
        .iter()
        .map(|d| {
            d.as_str()
                .map(str::to_owned)
                .ok_or("picture_sent: bad digest")
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PictureSent {
        agent: agent(v, "agent")?,
        request: number(v, "request")?,
        model: text(v, "model")?,
        digests,
    })
}

pub fn encode_settled(line: &PictureSettled) -> Value {
    json!({
        "picture_settled": {
            "agent": line.agent.0,
            "request": line.request,
            "end": line.end.word(),
        }
    })
}

pub fn decode_settled(v: &Value) -> Result<PictureSettled, String> {
    let end = text(v, "end")?;
    let end =
        SettledEnd::parse(&end).ok_or_else(|| format!("picture_settled: unknown end {end:?}"))?;
    Ok(PictureSettled {
        agent: agent(v, "agent")?,
        request: number(v, "request")?,
        end,
    })
}

pub fn encode_left(line: &PictureLeft) -> Value {
    let mut body = json!({
        "agent": line.agent.0,
        "call": line.call.0,
        "digest": line.digest,
        "request": line.request,
        "why": why_word(line.why),
    });
    if let Value::Object(map) = &mut body {
        if let Some(code) = line.status {
            map.insert("status".to_owned(), json!(code));
        }
        if let Some(model) = &line.model {
            map.insert("model".to_owned(), json!(model));
        }
    }
    json!({"picture_left": body})
}

pub fn decode_left(v: &Value) -> Result<PictureLeft, String> {
    let why_str = text(v, "why")?;
    let why =
        parse_why(&why_str).ok_or_else(|| format!("picture_left: unknown why {why_str:?}"))?;
    let status = v
        .get("status")
        .and_then(Value::as_u64)
        .and_then(|n| u16::try_from(n).ok());
    Ok(PictureLeft {
        agent: agent(v, "agent")?,
        call: CallId(number(v, "call")?),
        digest: text(v, "digest")?,
        request: number(v, "request")?,
        why,
        status,
        model: optional(v, "model"),
    })
}

/// Encode `Outcome.pictures` metadata (never bytes) for a `returned` line.
pub fn encode_metadata(pics: &[Picture]) -> Value {
    Value::Array(
        pics.iter()
            .map(|p| {
                json!({
                    "digest": p.digest,
                    "kind": match p.kind {
                        Kind::Png => "png",
                        Kind::Other => "other",
                    },
                    "bytes": p.bytes,
                    "width": p.width,
                    "height": p.height,
                    "path": p.path,
                })
            })
            .collect(),
    )
}

/// Decode `Outcome.pictures` metadata from a `returned` line (empty when absent).
pub fn decode_metadata(value: &Value) -> Result<Vec<Picture>, String> {
    let Some(list) = value.get("pictures").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    list.iter()
        .map(|one| {
            let kind = match text(one, "kind")?.as_str() {
                "png" => Kind::Png,
                "other" => Kind::Other,
                other => return Err(format!("unknown picture kind {other:?}")),
            };
            Ok(Picture {
                digest: text(one, "digest")?,
                kind,
                bytes: number(one, "bytes")?,
                width: number(one, "width")?,
                height: number(one, "height")?,
                path: text(one, "path")?,
            })
        })
        .collect()
}
