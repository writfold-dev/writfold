//! Journal encoding and decoding for `compose_look` lines (#1864).
use super::decode::{agent, number, text};
use serde_json::{Value, json};
use writfold_harness::id::{AgentId, CallId};
use writfold_harness::port::ComposeLook;

/// One decoded `compose_look` journal line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComposeLookLine {
    pub call: CallId,
    pub agent: AgentId,
    pub index: usize,
    pub line: u32,
    pub tool: String,
    pub subject: String,
    pub status: String,
    pub digest: String,
    pub bytes: usize,
}

/// Encode one look inside `compose` with its answer digest.
pub fn encode(call: CallId, agent: AgentId, look: &ComposeLook) -> Value {
    json!({
        "compose_look": {
            "call": call.0,
            "agent": agent.0,
            "index": look.index,
            "line": look.line,
            "tool": look.tool,
            "subject": look.subject,
            "status": look.status,
            "digest": look.digest,
            "bytes": look.bytes,
        }
    })
}

/// Decode one `compose_look` object from the journal.
pub fn decode(v: &Value) -> Result<ComposeLookLine, String> {
    Ok(ComposeLookLine {
        call: CallId(number(v, "call")?),
        agent: agent(v, "agent")?,
        index: usize::try_from(number(v, "index")?).unwrap_or(0),
        line: u32::try_from(number(v, "line")?).unwrap_or(1),
        tool: text(v, "tool")?,
        subject: text(v, "subject")?,
        status: text(v, "status")?,
        digest: text(v, "digest")?,
        bytes: usize::try_from(number(v, "bytes")?).unwrap_or(0),
    })
}
