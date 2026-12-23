//! The line that says a report is about to be sent (#890): written and
//! synced before anything leaves, so a session that ends in between says
//! what it was doing.
use serde_json::{Value, json};

/// The line for the send of the draft `id`, whose bytes have `digest`.
pub fn encode(id: &str, digest: &str) -> Value {
    json!({"report": {"sending": id, "digest": digest}})
}

/// What such a line says.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Sending {
    pub id: String,
    pub digest: String,
}

pub fn decode(value: &Value) -> Result<Sending, String> {
    let text = |key: &str| {
        (value[key].as_str().map(str::to_owned))
            .ok_or_else(|| format!("a report line has no {key:?}"))
    };
    Ok(Sending {
        id: text("sending")?,
        digest: text("digest")?,
    })
}
