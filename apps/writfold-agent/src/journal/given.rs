//! What the model was given for its calls (#1587), where no other line holds
//! it: a refusal's words, a stop, the report a child returned. A result that
//! its `returned` line holds is not written twice.
use serde_json::{Value, json};
use writfold_harness::{
    event::Released,
    id::{AgentId, CallId},
    tool::Outcome,
};

/// The notes that speak of a call or of what calls came to.
const NOTES: [&str; 4] = ["batch", "mail", "spawn", "stopped"];

/// The line for one thing given to `agent`'s model, if it needs one.
/// `returned` says what the `returned` line of a call holds.
pub fn encode(
    agent: AgentId,
    released: &Released,
    returned: impl Fn(CallId) -> Option<Outcome>,
) -> Option<Value> {
    let held = |call: CallId, outcome: &Outcome| {
        returned(call)
            .is_some_and(|line| line.text == outcome.text && line.status == outcome.status)
    };
    let result = |call: CallId, outcome: &Outcome| {
        (!held(call, outcome)).then(|| {
            json!({"call": call.0, "status": super::codec::status_name(outcome.status),
                   "text": outcome.text})
        })
    };
    let mut body = match released {
        Released::Result { call, outcome } => result(*call, outcome)?,
        Released::Attached {
            path,
            call,
            outcome,
        } => {
            let mut body = result(*call, outcome)?;
            body["path"] = json!(path);
            body
        }
        Released::Refusal { call, reason, fix } => {
            json!({"call": call.0, "refused": reason, "fix": fix})
        }
        Released::NotAttached { path, reason, fix } => {
            json!({"path": path, "refused": reason, "fix": fix})
        }
        Released::Interrupted { call } => json!({"call": call.0, "interrupted": true}),
        Released::Note { source, text } if NOTES.contains(&source.as_str()) => {
            json!({"note": source, "text": text})
        }
        Released::Note { .. }
        | Released::Start { .. }
        | Released::Prompt { .. }
        | Released::Mail { .. } => return None,
    };
    body["agent"] = json!(agent.0);
    Some(json!({"given": body}))
}

/// One line read back.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Given {
    pub agent: AgentId,
    pub call: Option<CallId>,
    /// The words the model got: a result's text, or why it was refused.
    pub said: String,
}

pub fn decode(v: &Value) -> Result<Given, String> {
    let agent = v["agent"].as_u64().ok_or("given: no agent")?;
    let agent = u32::try_from(agent).map_err(|why| why.to_string())?;
    let said = (v["text"].as_str()).or_else(|| v["refused"].as_str());
    let said = match (said, v["interrupted"].as_bool()) {
        (Some(said), _) => said.to_owned(),
        (None, Some(true)) => String::new(),
        _ => return Err("given: nothing said".to_owned()),
    };
    Ok(Given {
        agent: AgentId(agent),
        call: v["call"].as_u64().map(CallId),
        said,
    })
}
