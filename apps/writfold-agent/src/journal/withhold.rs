//! Durable journal line for text withheld after a provider refusal (#1598):
//! `text_withheld` is appended and fsynced BEFORE sending the retry so that
//! a resume reconstructs and sends the exact same withheld bytes.
use super::decode::{agent, number, text};
use serde_json::{Value, json};
use writfold_harness::id::{AgentId, CallId};

/// `text_withheld`: fsynced before retrying a request after 400/413/422 refusal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TextWithheld {
    pub agent: AgentId,
    /// Stable per-agent item key: `"call:<id>"`, `"attach:<id>"`, or `"note:<seq>"`.
    pub item_ref: String,
    /// `"result"`, `"attachment"`, or `"note"`.
    pub unit: String,
    /// Operator-facing name (`read path`, `@path`, `note (source)`).
    pub label: String,
    /// Original character count of the withheld text.
    pub chars: usize,
    /// Provider HTTP status code (400, 413, or 422).
    pub status: u16,
    /// Scrubbed single-line provider reason.
    pub reason: String,
    /// Exact one-line replacement text sent on the wire (`[withheld: ...; N chars]`).
    pub replacement: String,
    /// Monotonic withhold request number.
    pub request: u64,
    /// Call ID when the withheld item is a tool result or `@` attachment.
    pub call: Option<CallId>,
}

pub fn encode(line: &TextWithheld) -> Value {
    let mut body = json!({
        "agent": line.agent.0,
        "item_ref": line.item_ref,
        "unit": line.unit,
        "label": line.label,
        "chars": line.chars,
        "status": line.status,
        "reason": line.reason,
        "replacement": line.replacement,
        "request": line.request,
    });
    if let (Value::Object(map), Some(call)) = (&mut body, line.call) {
        map.insert("call".to_owned(), json!(call.0));
    }
    json!({"text_withheld": body})
}

pub fn decode(v: &Value) -> Result<TextWithheld, String> {
    let chars_u64 = number(v, "chars")?;
    let chars =
        usize::try_from(chars_u64).map_err(|_| format!("chars {chars_u64} out of range"))?;
    let status_u64 = number(v, "status")?;
    let status =
        u16::try_from(status_u64).map_err(|_| format!("status {status_u64} out of range"))?;
    let call = v.get("call").and_then(Value::as_u64).map(CallId);
    Ok(TextWithheld {
        agent: agent(v, "agent")?,
        item_ref: text(v, "item_ref")?,
        unit: text(v, "unit")?,
        label: text(v, "label")?,
        chars,
        status,
        reason: text(v, "reason")?,
        replacement: text(v, "replacement")?,
        request: number(v, "request")?,
        call,
    })
}
