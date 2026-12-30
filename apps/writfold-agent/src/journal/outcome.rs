//! Outcome and `asked` line encoding/decoding (#920, #1514): single-stored
//! command output via `chunks_digest` + `head`/`tail`, closed result `class`,
//! and question `right` lines.
use super::decode::{agent, number, optional, text};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use writfold_core::extent::Lines;
use writfold_harness::{
    did::Did,
    id::{AgentId, CallId, RequestId},
    tool::{Coverage, Outcome, Receipt, ResultClass, Status},
};

/// Encode an `Outcome`, deduplicating streamed `chunks` when they appear
/// verbatim in `out.text` (#920).
pub fn encode_outcome(out: &Outcome, chunks: Option<&str>) -> Value {
    let receipt = &out.receipt;
    let coverage = match receipt.coverage {
        Coverage::Whole => json!("whole"),
        Coverage::Partial { left } => json!({"partial": left}),
        Coverage::Unknown => json!("unknown"),
    };
    let lines = (receipt.lines)
        .map(|at| json!({"first": at.first, "returned": at.returned, "total": at.total}));
    let text_digest = crate::digest::of_text(&out.text);
    let mut obj = json!({
        "status": super::codec::status_name(out.status),
        "record": receipt.record,
        "source": receipt.source,
        "coverage": coverage,
        "lines": lines,
        "did": out.did.iter().map(|did| did.words()).collect::<Vec<_>>(),
        "text_digest": text_digest,
    });
    if let Value::Object(map) = &mut obj {
        if !out.pictures.is_empty() {
            map.insert(
                "pictures".to_owned(),
                super::picture::encode_metadata(&out.pictures),
            );
        }
        if let Some(streamed) = chunks.filter(|s| !s.is_empty())
            && let Some(pos) = out.text.find(streamed)
        {
            let head = &out.text[..pos];
            let tail = &out.text[pos + streamed.len()..];
            map.insert(
                "chunks_digest".to_owned(),
                json!(crate::digest::of_text(streamed)),
            );
            if !head.is_empty() {
                map.insert("head".to_owned(), json!(head));
            }
            if !tail.is_empty() {
                map.insert("tail".to_owned(), json!(tail));
            }
        } else {
            map.insert("text".to_owned(), json!(out.text));
        }
    }
    obj
}

/// Encode a `ToolReturned` line with chunk deduplication (#920) and closed
/// failure `class` (#1514).
pub fn encode_returned(
    call: CallId,
    out: &Outcome,
    chunks: Option<&str>,
    class: ResultClass,
) -> Value {
    json!({
        "applied": {
            "returned": {
                "call": call.0,
                "class": class.word(),
                "outcome": encode_outcome(out, chunks),
            }
        }
    })
}

/// Decode an `Outcome`, reconstructing single-stored text from buffered
/// `output` chunks when `chunks_digest` is used (#920).
pub fn decode_outcome(
    call: CallId,
    value: &Value,
    chunks: &mut BTreeMap<CallId, String>,
) -> Result<Outcome, String> {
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
    let text = decode_text(call, value, chunks)?;
    let pictures = super::picture::decode_metadata(value)?;
    Ok(Outcome {
        pictures,
        status,
        text,
        receipt: Receipt {
            record: optional(value, "record"),
            source: optional(value, "source"),
            coverage,
            lines,
        },
        did: decode_did(&value["did"])?,
    })
}

fn decode_text(
    call: CallId,
    value: &Value,
    chunks: &mut BTreeMap<CallId, String>,
) -> Result<String, String> {
    if let Some(direct) = value.get("text").and_then(Value::as_str) {
        chunks.remove(&call);
        return Ok(direct.to_owned());
    }
    let want_chunks = value
        .get("chunks_digest")
        .and_then(Value::as_str)
        .ok_or("no text \"text\" and no \"chunks_digest\"")?;
    let streamed = chunks.remove(&call).unwrap_or_default();
    let got_chunks = crate::digest::of_text(&streamed);
    if got_chunks != want_chunks {
        return Err(format!(
            "returned chunks_digest mismatch for call {}: expected {want_chunks}, got {got_chunks}",
            call.0
        ));
    }
    let head = value.get("head").and_then(Value::as_str).unwrap_or("");
    let tail = value.get("tail").and_then(Value::as_str).unwrap_or("");
    let full = format!("{head}{streamed}{tail}");
    if let Some(want_text) = value.get("text_digest").and_then(Value::as_str) {
        let got_text = crate::digest::of_text(&full);
        if got_text != want_text {
            return Err(format!(
                "returned text_digest mismatch for call {}: expected {want_text}, got {got_text}",
                call.0
            ));
        }
    }
    Ok(full)
}

fn decode_did(value: &Value) -> Result<Vec<Did>, String> {
    let words = value.as_array().map(Vec::as_slice).unwrap_or_default();
    (words.iter())
        .map(|word| {
            (word.as_str().and_then(Did::parse)).ok_or_else(|| format!("unknown act {word}"))
        })
        .collect()
}

/// Encode an `asked` line naming the question's right/rung (#1514).
pub fn encode_asked(request: RequestId, agent_id: AgentId, call: CallId, right: &str) -> Value {
    json!({
        "asked": {
            "request": request.0,
            "agent": agent_id.0,
            "call": call.0,
            "right": right,
        }
    })
}

/// Decode an `asked` line (#1514).
pub fn decode_asked(value: &Value) -> Result<(RequestId, AgentId, CallId, String), String> {
    Ok((
        RequestId(number(value, "request")?),
        agent(value, "agent")?,
        CallId(number(value, "call")?),
        text(value, "right")?,
    ))
}
